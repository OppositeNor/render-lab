//! The session's value path: a call's values are all resolved and checked before any of them is set.

use super::with_test;

#[test]
fn a_map_with_one_refused_value_resolves_none_of_its_keys() {
    with_test(|| {
        let values = |json: serde_json::Value| json.as_object().unwrap().clone();
        // The good key beside a wrong type or an out-of-range number is not resolved either, so a refused call
        // applies nothing and every value it named keeps what it had.
        for refused in [
            serde_json::json!({"probe.count": 4.0, "probe.radius": null}),
            serde_json::json!({"probe.count": 4.0, "probe.radius": 99.0}),
        ] {
            let named = refused.to_string();
            assert!(
                crate::viewer::session::resolve_values(&values(refused)).is_err(),
                "{named}"
            );
        }
        // The good key alone resolves.
        assert_eq!(
            crate::viewer::session::resolve_values(&values(
                serde_json::json!({"probe.count": 4.0})
            ))
            .unwrap(),
            vec![("probe.count".to_string(), 4.0)]
        );
    })
}
