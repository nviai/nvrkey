//! IBus's serialized objects, as GVariant/D-Bus values.
//!
//! Every `IBusSerializable` travels as a variant holding a structure: its type name, a dictionary
//! of attachments, then the fields its class appends (`ibus_serializable_serialize_object` in
//! `src/ibusserializable.c`, then each class's `serialize`). The formats used here:
//!
//! - `IBusText` (`src/ibustext.c`): `(sa{sv}sv)`: name, attachments, the text, and its
//!   `IBusAttrList` in a variant.
//! - `IBusAttrList` (`src/ibusattrlist.c`): `(sa{sv}av)`: the attributes, each in a variant.
//! - `IBusProperty` (`src/ibusproperty.c`): `(sa{sv}suvsvbbuvv)`: key, type, label (text),
//!   icon, tooltip (text), sensitive, visible, state, sub-properties (`IBusPropList`), symbol
//!   (text, appended last for compatibility).
//! - `IBusPropList` (`src/ibusproplist.c`): `(sa{sv}av)`: the properties, each in a variant.
//!
//! The engine's signals carry these structures in a variant (`CommitText(v)`,
//! `RegisterProperties(v)`, `UpdateProperty(v)`).

use std::collections::HashMap;

use zvariant::{Array, Signature, StructureBuilder, Value};

use crate::menu::Prop;

/// The structure's header: the type name and no attachments.
fn object(name: &'static str) -> StructureBuilder<'static> {
    StructureBuilder::new()
        .add_field(name)
        .add_field(HashMap::<String, Value<'static>>::new())
}

/// A value in a variant (`v`). Explicit: zvariant's conversions take a `Value` for the value
/// it holds, not for a variant.
fn variant(value: Value<'static>) -> Value<'static> {
    Value::Value(Box::new(value))
}

/// An array of serialized objects (`av`).
fn array(items: Vec<Value<'static>>) -> Value<'static> {
    let mut array = Array::new(&Signature::Variant);
    for item in items {
        array.append(variant(item)).expect("a variant in an av");
    }
    Value::Array(array)
}

fn build(builder: StructureBuilder<'static>) -> Value<'static> {
    Value::Structure(builder.build().expect("a non-empty structure"))
}

/// An empty `IBusAttrList`.
pub fn attr_list() -> Value<'static> {
    build(object("IBusAttrList").append_field(array(Vec::new())))
}

/// An `IBusText` without attributes.
pub fn text(s: &str) -> Value<'static> {
    build(
        object("IBusText")
            .add_field(s.to_owned())
            .append_field(variant(attr_list())),
    )
}

/// An `IBusProperty`.
pub fn property(p: &Prop) -> Value<'static> {
    build(
        object("IBusProperty")
            .add_field(p.key.clone())
            .add_field(p.kind as u32)
            .append_field(variant(text(&p.label)))
            .add_field(String::new()) // icon
            .append_field(variant(text(&p.tooltip)))
            .add_field(true) // sensitive
            .add_field(true) // visible
            .add_field(u32::from(p.checked))
            .append_field(variant(prop_list(&[]))) // no sub-properties
            .append_field(variant(text(&p.symbol))),
    )
}

/// An `IBusPropList`.
pub fn prop_list(props: &[Prop]) -> Value<'static> {
    build(object("IBusPropList").append_field(array(props.iter().map(property).collect())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu;
    use zvariant::serialized::Context;
    use zvariant::LE;

    fn signature(v: &Value) -> String {
        v.value_signature().to_string()
    }

    /// Serialize as a signal body would (a variant), and read it back.
    fn round_trip(v: &Value<'static>) {
        let ctxt = Context::new_dbus(LE, 0);
        let bytes = zvariant::to_bytes(ctxt, v).expect("serializes");
        let (back, _): (Value, _) = bytes.deserialize().expect("deserializes");
        assert_eq!(&back, v);
    }

    #[test]
    fn formats() {
        assert_eq!(signature(&attr_list()), "(sa{sv}av)");
        assert_eq!(signature(&text("Việt")), "(sa{sv}sv)");
        let props = menu::props(&nvrkey_app::Settings::default());
        assert_eq!(signature(&property(&props[0])), "(sa{sv}suvsvbbuvv)");
        assert_eq!(signature(&prop_list(&props)), "(sa{sv}av)");
    }

    #[test]
    fn fields() {
        let Value::Structure(s) = text("ệ") else {
            panic!()
        };
        let fields = s.fields();
        assert_eq!(fields[0], Value::from("IBusText"));
        assert_eq!(fields[2], Value::from("ệ"));
        assert!(matches!(&fields[3], Value::Value(inner) if signature(inner) == "(sa{sv}av)"));
    }

    /// The D-Bus marshalling of `<("IBusText", {}, "a", <("IBusAttrList", {}, [])>)>`, laid out
    /// by hand: signature `(sa{sv}sv)` (12 bytes, padded to 16), "IBusText" (16..29), empty
    /// a{sv} (32..36, padded to 40), "a" (40..46), signature `(sa{sv}av)` (46..58, padded to 64),
    /// "IBusAttrList" (64..81), empty a{sv} (84..88), empty av (88..92).
    #[test]
    fn wire_size() {
        let bytes = zvariant::to_bytes(Context::new_dbus(LE, 0), &text("a")).unwrap();
        assert_eq!(bytes.len(), 92);
        assert_eq!(&bytes[1..11], b"(sa{sv}sv)");
        assert_eq!(&bytes[47..57], b"(sa{sv}av)");
    }

    #[test]
    fn serializes() {
        round_trip(&text("Tiếng Việt"));
        round_trip(&prop_list(&menu::props(&nvrkey_app::Settings::default())));
    }
}
