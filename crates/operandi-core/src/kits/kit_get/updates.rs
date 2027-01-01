//! Update offers for installed renderer kits. A kit may name a repository,
//! never an arbitrary service, download URL or destination path.
use super::{Pick, Release, SUMS_FILE};
use crate::Result;
use crate::kit_manifest::{KitManifest, release_numbers};
use serde::{Deserialize, Serialize};

/// Accept two GitHub path components, never a URL or a relative path.
pub(crate) fn check_repo(repo: &str) -> Result<()> {
    let valid = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    match repo.split_once('/') {
        Some((owner, name)) if valid(owner) && valid(name) => Ok(()),
        _ => Err("[kit] update_repo needs a GitHub owner/repository".into()),
    }
}

/// The identity and installed version a check was made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub repo: String,
    pub version: String,
}

/// Keep just enough to reconstruct the checked asset paths after a restart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub tag: String,
    pub version: String,
}

fn numbers(version: &str) -> Result<Vec<u64>> {
    if version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && let Some(mut parts) = release_numbers(version)
    {
        // A missing trailing component counts as zero, as for min_operandi.
        while parts.last() == Some(&0) {
            parts.pop();
        }
        return Ok(parts);
    }
    Err("Update checks need a numeric kit version such as 1.2.3".into())
}

impl Source {
    /// Only renderer kits. Keep the existing catalogue as the authority
    /// for its own kits, even if a local copy names another repository.
    pub fn from_manifest(m: &KitManifest) -> Option<Self> {
        if m.renderers.is_empty() && m.hydra.is_none() {
            return None;
        }
        let kit = &m.kit;
        let repo = super::gettable(&kit.id)
            .map(|k| k.repo)
            .or(kit.update_repo.as_deref())?;
        Some(Self {
            id: kit.id.clone(),
            repo: repo.into(),
            version: kit.version.clone(),
        })
    }

    /// Like Get Kit, skip drafts, previews and releases for other systems.
    /// Never trust the tag as the kit version. Use the package name.
    pub fn check(&self, json: &[u8], platform: &str) -> Result<Option<Offer>> {
        let current = numbers(&self.version)?;
        let releases: Vec<Release> = serde_json::from_slice(json)
            .map_err(|_| "Could not read the GitHub release list".to_string())?;
        let prefix = format!("{}-", self.id);
        let suffix = format!("-{platform}.opkit");
        for release in releases.into_iter().filter(|r| !r.draft && !r.prerelease) {
            let Some(version) = release
                .assets
                .iter()
                .find_map(|a| a.name.strip_prefix(&prefix)?.strip_suffix(&suffix))
            else {
                continue;
            };
            if numbers(version)? <= current {
                return Ok(None);
            }
            let offer = Offer {
                tag: release.tag_name,
                version: version.into(),
            };
            let pick = self.package(&offer, platform)?;
            for (file, url) in [(pick.file.as_str(), &pick.url), (SUMS_FILE, &pick.sums_url)] {
                if !release
                    .assets
                    .iter()
                    .any(|a| a.name == file && a.browser_download_url == *url)
                {
                    return Err(format!("Missing or unexpected GitHub asset: {file}"));
                }
            }
            return Ok(Some(offer));
        }
        Err(format!("No published {} package for {platform}", self.id))
    }

    /// Validate even persisted offers before constructing a URL or filename.
    pub fn package(&self, offer: &Offer, platform: &str) -> Result<Pick> {
        check_repo(&self.repo)?;
        crate::kit_manifest::check_id(&self.id)?;
        if platform.is_empty()
            || !platform
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err("Unexpected platform".into());
        }
        let tag = &offer.tag;
        if matches!(tag.as_str(), "" | "." | "..")
            || !tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err("Unexpected release tag".into());
        }
        if numbers(&offer.version)? <= numbers(&self.version)? {
            return Err("This version is already installed or older".into());
        }
        let file = format!("{}-{}-{platform}.opkit", self.id, offer.version);
        let base = format!("https://github.com/{}/releases/download/{tag}", self.repo);
        Ok(Pick {
            url: format!("{base}/{file}"),
            sums_url: format!("{base}/{SUMS_FILE}"),
            file,
            tag: tag.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const PLATFORM: &str = "linux-x86_64";

    fn source() -> Source {
        Source {
            id: "sketch".into(),
            version: "1.0.9".into(),
            repo: "example/sketch".into(),
        }
    }

    fn release(version: &str) -> Value {
        let asset = |name: &str| {
            json!({
                "name": name,
                "browser_download_url": format!("https://github.com/example/sketch/releases/download/stable/{name}")
            })
        };
        json!({"tag_name": "stable", "assets":[
            asset(&format!("sketch-{version}-{PLATFORM}.opkit")), asset(SUMS_FILE)
        ]})
    }

    #[test]
    fn repository_is_optional_and_only_a_github_slug() {
        let manifest =
            "[kit]\nid='sketch'\nname='Sketch'\napi_version=3\nversion='1.0.9'\nlicence='MIT'\n";
        let parse = |repo: &str| {
            KitManifest::parse(&format!(
                "{manifest}{repo}\n[[renderer]]\nname='fast'\nlabel='Fast'\n[renderer.helper]\nany='bin/helper'"
            ))
        };
        assert!(Source::from_manifest(&parse("").unwrap()).is_none());
        assert_eq!(
            Source::from_manifest(&parse("update_repo='example/sketch'").unwrap()),
            Some(source())
        );
        for bad in [
            "../sketch",
            "https://example.com",
            "a/b/c",
            "a/..",
            "/b",
            "a/x?y",
            "a/%2F",
            "a/b#c",
            "a/",
        ] {
            assert!(parse(&format!("update_repo='{bad}'")).is_err(), "{bad}");
        }
    }

    #[test]
    fn checks_stable_packages_for_this_platform_in_numeric_order() {
        let mut draft = release("9");
        draft["draft"] = json!(true);
        let mut preview = release("8");
        preview["prerelease"] = json!(true);
        let mut other = release("7");
        other["assets"][0]["name"] = json!("sketch-7-macos-aarch64.opkit");
        let list = json!([draft, preview, other, release("1.0.10")]);
        let offer = source()
            .check(list.to_string().as_bytes(), PLATFORM)
            .unwrap()
            .unwrap();
        assert_eq!(offer.version, "1.0.10");
        for (version, newer) in [
            ("1.0.9", false),
            ("1.0.9.0", false),
            ("1.0.9.1", true),
            ("1.0.8.12", false),
        ] {
            assert_eq!(
                source()
                    .check(json!([release(version)]).to_string().as_bytes(), PLATFORM)
                    .unwrap()
                    .is_some(),
                newer
            );
        }
    }

    #[test]
    fn no_offer_for_missing_checksums_wrong_links_or_unsafe_names() {
        let mut missing = release("2");
        missing["assets"].as_array_mut().unwrap().pop();
        let mut wrong = release("2");
        wrong["assets"][0]["browser_download_url"] = json!("https://example.org/kit");
        for bad in [missing, wrong, release("2/../../x"), release("2-beta")] {
            assert!(
                source()
                    .check(json!([bad]).to_string().as_bytes(), PLATFORM)
                    .is_err()
            );
        }
        let bad = Offer {
            tag: "../x".into(),
            version: "2".into(),
        };
        assert!(source().package(&bad, PLATFORM).is_err());
        assert!(source().check(b"not JSON", PLATFORM).is_err());
    }
}
