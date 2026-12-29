use operandi_kit_api::abi::*;
use operandi_kit_api::capability::{self, Capability, Catalog, Requirement, Requirements};
use operandi_kit_api::fixture::{Recording, Reply, SCHEMA};
use std::mem::{offset_of, size_of};

#[test]
fn api4_capabilities_require_the_exact_major_and_resolve_as_a_unit() {
    let required = ["tool.input@1".into()];
    let optional = ["scene.raycast@1".into(), "fixture.echo@1".into()];
    let requirements = Requirements::parse(&required, &optional).unwrap();
    let mut catalog = Catalog::from([("tool.input@2".parse().unwrap(), Capability::default())]);
    assert_eq!(
        requirements.negotiate(&catalog).unwrap_err(),
        "Required capability tool.input@1 is unavailable"
    );
    let key: Requirement = "tool.input@1".parse().unwrap();
    let capability = Capability {
        minor: 3,
        limits: [("events".into(), 16)].into(),
    };
    catalog.insert(key.clone(), capability.clone());
    let echo: Requirement = "fixture.echo@1".parse().unwrap();
    catalog.insert(echo.clone(), Capability::default());
    let negotiated = requirements.negotiate(&catalog).unwrap();
    assert_eq!(
        negotiated,
        Catalog::from([(key, capability), (echo, Capability::default())])
    );
    assert_eq!(
        capability::query(&negotiated, "tool.input", 1)
            .unwrap()
            .minor,
        3
    );
    assert!(capability::query(&negotiated, "tool.input", 2).is_none());
    assert!(capability::query(&negotiated, "scene.raycast", 1).is_none());
    assert!(requirements.negotiate(&Catalog::new()).is_err());
    assert!(
        Requirements::parse(&required, &required)
            .unwrap_err()
            .contains("twice")
    );
    for invalid in [
        "no-major",
        "tool.input@0",
        "tool.input@01",
        "tool.input@1.2",
        "tool..input@1",
    ] {
        assert!(
            invalid
                .parse::<operandi_kit_api::capability::Requirement>()
                .is_err()
        );
    }
}

unsafe extern "C" fn query(_: Text, _: u32, _: Buffer<Limit>, _: *mut CapabilityInfo) -> Status {
    Status::UNAVAILABLE
}

#[test]
fn api4_abi_short_prefix_never_reads_a_missing_slot() {
    assert_eq!(size_of::<TableHeader>(), 8);
    assert_eq!(offset_of!(TableHeader, api_major), 4);
    assert_eq!(offset_of!(TableHeader, api_minor), 6);
    assert_eq!(offset_of!(HostV4, capability), 8);
    // 4.1 appended two slots; what 4.0 had stays where it was.
    assert_eq!(offset_of!(HostV4, reserve_result), HostV4::CAPABILITY_END);
    assert_eq!(
        size_of::<HostV4>(),
        offset_of!(HostV4, explain) + size_of::<Option<Explain>>()
    );
    assert_eq!(size_of::<Call>(), 8);
    // 4.1 appended the evaluators' revision; a 4.0 kit knows the header only.
    assert_eq!(
        offset_of!(KitV4, mesh_evaluate_revision),
        size_of::<TableHeader>()
    );
    assert_eq!(size_of::<KitV4>(), size_of::<TableHeader>() + 8);
    assert_eq!(size_of::<Status>(), 4);
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(size_of::<Text>(), 16);
        assert_eq!(size_of::<Limit>(), 24);
        assert_eq!(size_of::<Buffer<Limit>>(), 16);
        assert_eq!(size_of::<CapabilityInfo>(), 8);
        assert_eq!(offset_of!(TaggedValue, payload), 8);
        assert_eq!(size_of::<TaggedValue>(), 24);
        assert_eq!(size_of::<NamedValue>(), 40);
        assert_eq!(offset_of!(MeshCall, mesh), 16);
        assert_eq!(offset_of!(MeshCall, values), 32);
        assert_eq!(offset_of!(MeshCall, flags), 48);
        assert_eq!(offset_of!(MeshCall, seconds), 56);
        assert_eq!(offset_of!(MeshCall, action_center), 64);
        assert_eq!(offset_of!(MeshCall, symmetry), 160);
        assert_eq!(size_of::<MeshCall>(), 192);
    }

    let short = TableHeader {
        byte_size: size_of::<TableHeader>() as u32,
        api_major: MAJOR,
        api_minor: MINOR,
    };
    // SAFETY: only the initialized header is advertised. The slot lies outside it.
    assert!(unsafe { HostV4::capability_at((&raw const short).cast()) }.is_none());
    let mut host = HostV4 {
        header: TableHeader {
            byte_size: size_of::<HostV4>() as u32,
            ..short
        },
        capability: None,
        reserve_result: None,
        explain: None,
    };
    // SAFETY: each version advertises no more than the initialized host object.
    unsafe {
        assert!(HostV4::capability_at(&host).is_none());
        host.capability = Some(query);
        assert!(HostV4::capability_at(&host).is_some());
        host.header.api_major += 1;
        assert!(HostV4::capability_at(&host).is_none());
    }
}

#[test]
fn api4_fixture_round_trips_with_stamped_owned_replies() {
    let fixture = include_str!("../../../fixtures/kit-api/v1/exchanges.json");
    let recording: Recording = serde_json::from_str(fixture).unwrap();
    assert_eq!(recording.schema, SCHEMA);
    for exchange in &recording.exchanges {
        assert_eq!(exchange.request.stamp, exchange.reply.stamp);
        assert_eq!(
            exchange.request.basis.document,
            exchange.request.stamp.document
        );
    }
    assert!(
        matches!(&recording.exchanges[0].reply.body, Reply::Echo { value } if *value == recording.exchanges[0].request)
    );
    let actual = serde_json::to_value(&recording).unwrap();
    let expected: serde_json::Value = serde_json::from_str(fixture).unwrap();
    assert_eq!(actual, expected);
    assert!(
        serde_json::from_str::<Recording>(&fixture.replacen("\"schema\": 1", "\"schema\": 2", 1))
            .is_err()
    );
}
