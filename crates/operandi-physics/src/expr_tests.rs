//! Rule expressions (expr.rs): what parses, what each part gives, and
//! the messages for text that doesn't parse.

use crate::expr::{FieldRead, Global, OWN, Scope, eval, parse};

/// An element at (1, 2, 3) moving (0, -4, 0), age 0.5, id 7, with
/// values heat = 0.25 and fuel = 2, at frame 10 of 24 per second, 3 m
/// from point 0.
struct Fixed;

impl Scope for Fixed {
    fn own(&self, k: usize) -> f32 {
        match OWN[k] {
            "x" => 1.0,
            "y" => 2.0,
            "z" => 3.0,
            "vy" => -4.0,
            "speed" => 4.0,
            "age" => 0.5,
            "id" => 7.0,
            _ => 0.0,
        }
    }
    fn value(&self, k: usize) -> f32 {
        [0.25, 2.0][k]
    }
    fn global(&self, g: Global) -> f32 {
        match g {
            Global::Frame => 10.0,
            Global::Time => 10.0 / 24.0,
            Global::Dt => 1.0 / 24.0,
            Global::Pi => std::f32::consts::PI,
        }
    }
    fn near(&self, _: usize) -> f32 {
        3.0
    }
    fn pos(&self, _: usize, axis: usize) -> f32 {
        [4.0, 5.0, 6.0][axis]
    }
    fn around(&self, k: usize) -> f32 {
        [5.0, 6.0][k]
    }
    fn rand(&self) -> f32 {
        0.75
    }
    /// Field item 0 holds density 0.5, temperature 300, fuel 0.125, air
    /// flow (1, 2, 3), a distance of -0.25 and a depth of 0.0625; item 1
    /// holds ten times as
    /// much.
    fn field(&self, k: usize, read: FieldRead) -> f32 {
        let one = match read {
            FieldRead::Density => 0.5,
            FieldRead::Temperature => 300.0,
            FieldRead::Fuel => 0.125,
            FieldRead::Flow(axis) => [1.0, 2.0, 3.0][axis],
            FieldRead::Distance => -0.25,
            FieldRead::Depth => 0.0625,
        };
        one * [1.0, 10.0][k]
    }
}

fn value(text: &str) -> f32 {
    let p = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    eval(&p.expr, &Fixed)
}

#[test]
fn arithmetic_follows_the_usual_order() {
    for (text, want) in [
        ("1 + 2 * 3", 7.0),
        ("(1 + 2) * 3", 9.0),
        ("2 ^ 3 ^ 2", 512.0),
        ("-2 ^ 2", -4.0),
        ("7 % 4", 3.0),
        ("10 / 4 - 1", 1.5),
        ("1.5e1 + .5", 15.5),
    ] {
        assert_eq!(value(text), want, "{text}");
    }
}

#[test]
fn comparisons_and_logic_give_one_or_zero() {
    for (text, want) in [
        ("@y > 1", 1.0),
        ("@y <= 1", 0.0),
        ("@id == 7 && @age < 1", 1.0),
        ("@id != 7 || @vy < 0", 1.0),
        ("!(@x == 1)", 0.0),
        ("@heat >= 0.25", 1.0),
    ] {
        assert_eq!(value(text), want, "{text}");
    }
}

#[test]
fn names_read_the_element_values_and_the_frame() {
    assert_eq!(value("@x + @y + @z"), 6.0);
    assert_eq!(value("@speed"), 4.0);
    assert_eq!(value("@heat + @fuel"), 2.25);
    assert_eq!(value("frame"), 10.0);
    assert!((value("time") - 10.0 / 24.0).abs() < 1e-6);
    assert!((value("dt * 24") - 1.0).abs() < 1e-6);
    assert_eq!(value("near(Ember) + near(\"Big Ember\")"), 6.0);
    assert_eq!(value("rand()"), 0.75);
    let p = parse("@heat + @fuel + @heat + near(A) + near(A)").unwrap();
    assert_eq!(p.values, ["heat", "fuel"]);
    assert_eq!(p.points, ["A"]);
}

#[test]
fn functions_work_and_nothing_gives_a_non_number() {
    for (text, want) in [
        ("abs(-3)", 3.0),
        ("min(2, 5) + max(2, 5)", 7.0),
        ("clamp(@heat + 1, 0, 1)", 1.0),
        ("sqrt(16)", 4.0),
        ("floor(2.7)", 2.0),
        ("smoothstep(0, 1, 0.5)", 0.5),
        ("sin(0) + cos(0)", 1.0),
        ("if(@y > 1, 4, 9)", 4.0),
        ("if(@y > 5, 4, 9)", 9.0),
        ("around(@heat, 0.1) + around(@burn, 0.2) * 10", 65.0),
        ("around(@heat, 0.1) - around(@heat, 0.1)", 0.0),
        ("1 / 0", 0.0),
        ("sqrt(-1)", 0.0),
    ] {
        assert_eq!(value(text), want, "{text}");
    }
}

#[test]
fn bad_text_says_what_and_where() {
    for (text, says, at) in [
        ("", "empty", 0),
        ("1 +", "ends too soon", 3),
        ("@", "needs a name", 0),
        ("heat > 1", "heat isn't known", 0),
        ("@heat = 1", "use ==", 6),
        ("foo(1)", "foo isn't known", 0),
        ("min(1)", "min takes 2", 6),
        ("near(1)", "near( ) takes an item", 5),
        ("around(1, 2)", "around( ) takes a value", 7),
        ("around(@x, 2)", "around( ) takes a value", 7),
        ("around(@heat, -1)", "around( ) takes a value", 14),
        ("around(@heat, @r)", "around( ) takes a value", 14),
        ("(1 + 2", ") expected", 6),
        ("1 $ 2", "$ isn't understood", 2),
        ("\"open", "quote isn't closed", 0),
        ("1 2", "isn't understood here", 2),
    ] {
        let e = parse(text).expect_err(text);
        assert!(e.message.contains(says), "{text}: {e}");
        assert_eq!(e.at, at, "{text}: {e}");
    }
    let p = parse("around(@heat, 0.1) + around(@burn, 0.2) + around(@heat, 0.1)").unwrap();
    assert_eq!(p.arounds, [("heat".into(), 0.1), ("burn".into(), 0.2)]);
    let deep = format!("{}1{}", "(".repeat(100), ")".repeat(100));
    assert!(parse(&deep).unwrap_err().message.contains("nested"));
    assert!(
        parse(&"1+".repeat(1500))
            .unwrap_err()
            .message
            .contains("at most")
    );
}

#[test]
fn pos_reads_where_an_item_is_and_shares_its_name_with_near() {
    assert_eq!(
        value("posx(Holder) + posy(Holder) * 10 + posz(Holder) * 100"),
        654.0
    );
    let p = parse("posy(Holder) - near(Holder) + posz(\"Other one\")").unwrap();
    assert_eq!(
        p.points,
        vec!["Holder".to_string(), "Other one".to_string()]
    );
    let e = parse("posx(1)").unwrap_err();
    assert!(e.message.starts_with("posx( ) takes an item"), "{e}");
}

#[test]
fn field_functions_read_their_item_and_share_its_name() {
    assert_eq!(value("density(Steam)"), 0.5);
    assert_eq!(value("temperature(Steam) + fuel(Steam)"), 300.125);
    assert_eq!(
        value("flowx(Steam) + flowy(Steam) * 10 + flowz(Steam) * 100"),
        321.0
    );
    assert_eq!(value("dist(Pan)"), -0.25);
    assert_eq!(value("depth(Beer)"), 0.0625);
    // A second item is a second field; one item read twice is one field.
    assert_eq!(value("density(Steam) + density(\"Hot air\")"), 5.5);
    let p = parse("dist(Pan) < 0.01 && temperature(Steam) > dist(Pan)").unwrap();
    assert_eq!(p.fields, ["Pan", "Steam"]);
    assert_eq!(
        p.field_reads(),
        [(0, FieldRead::Distance), (1, FieldRead::Temperature)]
    );
    // Fields and near() points are separate lists.
    let p = parse("near(Pan) + dist(Pan)").unwrap();
    assert_eq!((p.points.len(), p.fields.len()), (1, 1));
}

#[test]
fn a_field_function_needs_an_item() {
    for (text, start) in [
        ("density(2)", "density( ) takes an item"),
        ("dist()", "dist( ) takes an item"),
        ("flowy(@heat)", "flowy( ) takes an item"),
    ] {
        let e = parse(text).unwrap_err();
        assert!(e.message.starts_with(start), "{text}: {e}");
    }
}
