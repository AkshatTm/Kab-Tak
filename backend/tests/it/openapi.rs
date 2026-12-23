use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::server::{Server, send};

static SPEC: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../ui/src/api/openapi.json")).unwrap()
});

pub fn operations() -> Vec<(String, String)> {
    let paths = SPEC["paths"].as_object().unwrap();
    paths
        .iter()
        .flat_map(|(path, methods)| {
            let methods = methods.as_object().unwrap().keys();
            methods.map(move |method| (method.to_uppercase(), path.clone()))
        })
        .collect()
}

pub fn template(method: &str, path: &str) -> Option<String> {
    let path = path.split('?').next().unwrap();
    let segments: Vec<&str> = path.split('/').collect();
    let mut found: Vec<String> = operations()
        .into_iter()
        .filter(|(known, _)| known == method)
        .map(|(_, template)| template)
        .filter(|template| {
            let parts: Vec<&str> = template.split('/').collect();
            parts.len() == segments.len()
                && parts
                    .iter()
                    .zip(&segments)
                    .all(|(part, segment)| part.starts_with('{') || part == segment)
        })
        .collect();
    found.sort_by_key(|template| template.matches('{').count());
    found.into_iter().next()
}

pub fn conforms(method: &str, path: &str, status: u16, body: &[u8]) {
    let Some(template) = template(method, path) else {
        return;
    };
    let responses = &SPEC["paths"][&template][method.to_lowercase()]["responses"];
    let declared = &responses[status.to_string()];
    if status < 300 {
        assert!(
            !declared.is_null(),
            "{method} {template} undeclared {status}"
        );
    }
    let schema = &declared["content"]["application/json"]["schema"];
    if schema.is_null() {
        return;
    }
    let value: Value = serde_json::from_slice(body).unwrap();
    if status == 422 && value["detail"].is_string() {
        return;
    }
    let mut schema = schema.clone();
    schema["components"] = SPEC["components"].clone();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|error| error.to_string())
        .collect();
    assert!(errors.is_empty(), "{method} {path} {status}: {errors:?}");
}

#[test]
fn every_documented_operation_is_routed_behind_the_token() {
    let server = Server::new();
    assert!(!operations().is_empty());
    for (method, template) in operations() {
        let path = template.replace("{task_id}", "nope");
        let body = (method != "GET").then_some("{}");
        let bare = send(server.port(), &method, &path, &[], body.map(|_| ""));
        assert_eq!(bare.status, 401, "{method} {path}");
        assert_eq!(bare.json(), json!({"detail": "invalid token"}));
        let body = body.map(|_| json!({}));
        let reply = server.call(&method, &path, body);
        let text = String::from_utf8_lossy(&reply.body);
        assert_ne!(reply.status, 405, "{method} {path}");
        assert!(reply.status < 500, "{method} {path}: {text}");
        assert!(!text.contains("Not Found"), "{method} {path}");
    }
}
