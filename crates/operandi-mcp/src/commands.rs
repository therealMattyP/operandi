//! What each `command_run` command takes. The table and the runner moved
//! to core (`operandi_core::command_exec`, extensibility stage 2) so the
//! app's command line runs the same commands; this module keeps the old
//! paths working.
pub use operandi_core::command_exec::{
    Arg, CommandSpec, check_args, check_keys, help, help_entry, markdown, spec, specs, summary,
};

/// A JSON number, or a number written as text: some clients send a value
/// such as 1.0 as "1.0" when a tool's schema gives it no type (#1962).
/// Only finite numbers.
pub fn number_value(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
        .filter(|n: &f64| n.is_finite())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn numbers_may_come_as_text() {
        assert_eq!(super::number_value(&json!(1.0)), Some(1.0));
        assert_eq!(super::number_value(&json!(1)), Some(1.0));
        assert_eq!(super::number_value(&json!("1.0")), Some(1.0));
        assert_eq!(super::number_value(&json!(" 2 ")), Some(2.0));
        assert_eq!(super::number_value(&json!("wide")), None);
        assert_eq!(super::number_value(&json!("NaN")), None);
    }
}
