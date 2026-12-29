use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_contract::KitContract;
use operandi_kit_api::capability::{Capability, Catalog, Requirement};

const FIXTURE: &str = include_str!("../../../fixtures/kit-api/v1/contract.toml");

#[test]
fn kit_api_contract_negotiation_is_explicit_and_repeated_on_reload() {
    let contract = KitContract::parse(FIXTURE).unwrap();
    assert_eq!(contract.kit.id, "loom");
    assert!(
        KitManifest::parse(FIXTURE)
            .unwrap_err()
            .contains("has API 3")
    );
    let catalog = Catalog::new();
    assert!(
        contract
            .negotiate(&catalog)
            .unwrap_err()
            .contains("fixture.echo@1")
    );
    let echo: Requirement = "fixture.echo@1".parse().unwrap();
    let offer = Capability {
        minor: 1,
        limits: [("messages".into(), 1)].into(),
    };
    let catalog = Catalog::from([(echo, offer)]);
    assert_eq!(contract.negotiate(&catalog).unwrap(), catalog);
    assert!(contract.negotiate(&Catalog::new()).is_err());
}

#[test]
fn kit_api_contract_keeps_manifest_validation_strict() {
    for (from, to, error) in [
        ("api_version = 4", "api_version = 5", "needs kit API 5"),
        ("api_version = 4", "api_version = 3", "need api_version = 4"),
        ("id = \"loom\"", "id = \"poly\"", "namespace"),
        (
            "name = \"Loom contract fixture\"",
            "name = \"\"",
            "needs a name",
        ),
        (
            "optional_capabilities",
            "optional_capabilties",
            "unknown field",
        ),
        ("scene.raycast@1", "fixture.echo@1", "declared twice"),
        ("[\"scene.raycast@1\"]", "[1]", "list of capability strings"),
    ] {
        let text = FIXTURE.replace(from, to);
        assert!(
            KitContract::parse(&text).unwrap_err().contains(error),
            "{text}"
        );
    }
    let future = format!("{FIXTURE}\nmin_operandi = \"999.0.0\"");
    assert!(
        KitContract::parse(&future)
            .unwrap_err()
            .contains("needs Operandi 999.0.0")
    );
    assert!(
        KitContract::parse(&format!("{FIXTURE}\n[[gadget]]"))
            .unwrap_err()
            .contains("unknown field")
    );
}
