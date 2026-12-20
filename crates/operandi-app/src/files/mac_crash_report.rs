//! The lines of a macOS crash report that matter for a bug report: the
//! exception, the termination reason and the crashed thread's frames.
//!
//! The crash prompt (bug_report.rs) puts these straight into the GitHub
//! crash form, so the person reporting only presses Submit. Before
//! 2026-12-19 the form asked them to drag the report file in from Finder,
//! and testers didn't (the maintainer, 2026-12-19).
//!
//! macOS writes two formats to ~/Library/Logs/DiagnosticReports:
//! - `.ips` (macOS 12 and later): a one-line JSON header, then a JSON body
//!   with `exception`, `termination`, `asi`, `faultingThread`, `threads`
//!   (each with `frames`) and `usedImages` (the libraries frames point into).
//! - `.crash` (older): plain text with "Exception Type:" lines and a
//!   "Thread N Crashed:" block.
//!
//! Both are read as plain data; nothing here runs or loads the report.
use serde_json::Value;

/// Frames kept from the crashed thread. The issue link is cut to fit
/// anyway (top frames first); this only bounds the work on a deep stack.
const MAX_FRAMES: usize = 200;

/// The report's key lines, or an empty list when the text is neither
/// format (the prompt then falls back to the short summary).
pub fn key_lines(text: &str) -> Vec<String> {
    let lines = ips_key_lines(text);
    if lines.is_empty() {
        crash_key_lines(text)
    } else {
        lines
    }
}

/// `.ips`: the body is the JSON after the header line.
fn ips_key_lines(text: &str) -> Vec<String> {
    let Some((_, body)) = text.split_once('\n') else {
        return Vec::new();
    };
    let Ok(report) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if let Some(line) = exception_line(&report["exception"]) {
        lines.push(line);
    }
    if let Some(codes) = report["exception"]["codes"].as_str() {
        lines.push(format!("Codes: {codes}"));
    }
    if let Some(line) = termination_line(&report["termination"]) {
        lines.push(line);
    }
    lines.extend(abort_messages(&report["asi"]));
    lines.extend(crashed_thread(&report));
    lines
}

/// "Exception: EXC_BAD_ACCESS / SIGSEGV (KERN_INVALID_ADDRESS at 0x10)".
fn exception_line(exception: &Value) -> Option<String> {
    let parts: Vec<&str> = ["type", "signal"]
        .iter()
        .filter_map(|k| exception[k].as_str())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut line = format!("Exception: {}", parts.join(" / "));
    if let Some(subtype) = exception["subtype"].as_str() {
        line.push_str(&format!(" ({subtype})"));
    }
    Some(line)
}

/// "Termination: SIGNAL 6 Abort trap: 6".
fn termination_line(termination: &Value) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(namespace) = termination["namespace"].as_str() {
        parts.push(namespace.to_owned());
    }
    if let Some(code) = termination["code"].as_i64() {
        parts.push(code.to_string());
    }
    if let Some(indicator) = termination["indicator"].as_str() {
        parts.push(indicator.to_owned());
    }
    (!parts.is_empty()).then(|| format!("Termination: {}", parts.join(" ")))
}

/// Messages a library left before aborting ("abort() called", a C++
/// exception's text), one line each.
fn abort_messages(asi: &Value) -> Vec<String> {
    let Some(libraries) = asi.as_object() else {
        return Vec::new();
    };
    libraries
        .iter()
        .flat_map(|(library, messages)| {
            messages
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(move |m| format!("Message ({library}): {}", m.trim()))
        })
        .collect()
}

/// "Crashed thread 3 (name):" then one line per frame.
fn crashed_thread(report: &Value) -> Vec<String> {
    let Some(threads) = report["threads"].as_array() else {
        return Vec::new();
    };
    let faulting = report["faultingThread"].as_u64().map(|n| n as usize);
    let Some((index, thread)) = threads
        .iter()
        .enumerate()
        .find(|(i, t)| t["triggered"].as_bool() == Some(true) || Some(*i) == faulting)
    else {
        return Vec::new();
    };
    let label = thread["name"]
        .as_str()
        .or_else(|| thread["queue"].as_str())
        .map(|n| format!(" ({n})"))
        .unwrap_or_default();
    let mut lines = vec![String::new(), format!("Crashed thread {index}{label}:")];
    let images = report["usedImages"].as_array();
    for (n, frame) in thread["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_FRAMES)
        .enumerate()
    {
        lines.push(frame_line(n, frame, images));
    }
    lines
}

/// "0   libcycles.dylib   ccl::Device::foo + 44", or the offset in the
/// library when the frame has no symbol.
fn frame_line(n: usize, frame: &Value, images: Option<&Vec<Value>>) -> String {
    let image = frame["imageIndex"]
        .as_u64()
        .and_then(|i| images?.get(i as usize))
        .and_then(|image| image["name"].as_str())
        .unwrap_or("???");
    let place = match frame["symbol"].as_str() {
        Some(symbol) => match frame["symbolLocation"].as_u64() {
            Some(at) => format!("{symbol} + {at}"),
            None => symbol.to_owned(),
        },
        None => format!("0x{:x}", frame["imageOffset"].as_u64().unwrap_or(0)),
    };
    format!("{n:<3} {image:<28} {place}")
}

/// `.crash`: the exception lines, any "Application Specific Information"
/// line, and the "Thread N Crashed:" block up to the next blank line.
fn crash_key_lines(text: &str) -> Vec<String> {
    const HEADERS: [&str; 3] = ["Exception Type:", "Exception Codes:", "Termination Reason:"];
    let mut lines = Vec::new();
    let mut all = text.lines().peekable();
    while let Some(line) = all.next() {
        if HEADERS.iter().any(|h| line.starts_with(h)) {
            lines.push(line.split_whitespace().collect::<Vec<_>>().join(" "));
        } else if line.starts_with("Application Specific Information:") {
            if let Some(next) = all.next_if(|l| !l.trim().is_empty()) {
                lines.push(format!("Message: {}", next.trim()));
            }
        } else if is_crashed_thread_heading(line) {
            lines.push(String::new());
            lines.push(line.trim().to_owned());
            lines.extend(
                all.by_ref()
                    .take_while(|l| !l.trim().is_empty())
                    .take(MAX_FRAMES)
                    .map(str::to_owned),
            );
            break;
        }
    }
    lines
}
/// "Thread 0 Crashed:" or "Thread 3 Crashed:: Dispatch queue: …".
fn is_crashed_thread_heading(line: &str) -> bool {
    line.strip_prefix("Thread ")
        .and_then(|rest| rest.split_once(' '))
        .is_some_and(|(n, rest)| {
            n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with("Crashed:")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An original, made-up `.ips` report with the fields the reader uses.
    const IPS: &str = r#"{"app_name":"operandi-app","bug_type":"309"}
{
  "exception" : {"codes":"0x0000000000000001, 0x0000000000000010","type":"EXC_BAD_ACCESS","signal":"SIGSEGV","subtype":"KERN_INVALID_ADDRESS at 0x0000000000000010"},
  "termination" : {"namespace":"SIGNAL","code":11,"indicator":"Segmentation fault: 11"},
  "asi" : {"libsystem_c.dylib":["abort() called"]},
  "faultingThread" : 1,
  "threads" : [
    {"id":1,"queue":"com.apple.main-thread","frames":[{"imageOffset":10,"imageIndex":0}]},
    {"id":2,"triggered":true,"name":"render","frames":[
      {"imageOffset":4096,"symbol":"ccl::Device::render","symbolLocation":44,"imageIndex":1},
      {"imageOffset":8192,"imageIndex":0}
    ]}
  ],
  "usedImages" : [{"name":"operandi-app"},{"name":"libcycles.dylib"}]
}"#;

    #[test]
    fn ips_reports_give_the_exception_and_the_crashed_threads_frames() {
        let lines = key_lines(IPS);
        assert_eq!(
            lines[0],
            "Exception: EXC_BAD_ACCESS / SIGSEGV (KERN_INVALID_ADDRESS at 0x0000000000000010)"
        );
        assert!(lines.contains(&"Codes: 0x0000000000000001, 0x0000000000000010".to_owned()));
        assert!(lines.contains(&"Termination: SIGNAL 11 Segmentation fault: 11".to_owned()));
        assert!(lines.contains(&"Message (libsystem_c.dylib): abort() called".to_owned()));
        let at = lines
            .iter()
            .position(|l| l == "Crashed thread 1 (render):")
            .unwrap();
        assert_eq!(
            lines[at + 1],
            format!("0   {:<28} ccl::Device::render + 44", "libcycles.dylib")
        );
        assert_eq!(lines[at + 2], format!("1   {:<28} 0x2000", "operandi-app"));
        assert_eq!(lines.len(), at + 3, "only the crashed thread: {lines:?}");
    }

    #[test]
    fn crash_text_reports_give_the_exception_and_the_crashed_thread() {
        let text = "Process: operandi-app [123]\n\
                    Exception Type:  EXC_CRASH (SIGABRT)\n\
                    Exception Codes: 0x0, 0x0\n\
                    Application Specific Information:\n\
                    abort() called\n\
                    \n\
                    Thread 0:\n\
                    0 libsystem_kernel.dylib 0x1 mach_msg + 8\n\
                    \n\
                    Thread 2 Crashed:: render\n\
                    0 libcycles.dylib 0x2 ccl::Device::render + 44\n\
                    1 operandi-app 0x3 0x1000 + 12\n\
                    \n\
                    Thread 3:\n";
        assert_eq!(
            key_lines(text),
            vec![
                "Exception Type: EXC_CRASH (SIGABRT)",
                "Exception Codes: 0x0, 0x0",
                "Message: abort() called",
                "",
                "Thread 2 Crashed:: render",
                "0 libcycles.dylib 0x2 ccl::Device::render + 44",
                "1 operandi-app 0x3 0x1000 + 12",
            ]
        );
    }

    #[test]
    fn other_text_gives_nothing() {
        assert!(key_lines("").is_empty());
        assert!(key_lines("{}\nnot json").is_empty());
        assert!(key_lines("hello\nworld").is_empty());
    }
}
