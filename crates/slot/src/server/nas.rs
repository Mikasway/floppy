use std::path::Path;

use super::{games, Reply, Request};
use crate::nas::{self, Fault};

const MAX_BODY: usize = 4096;

pub(super) fn serve(root: &Path, mut req: Request) -> Reply {
    if !req.query.is_empty() || req.body.len() > MAX_BODY as u64 {
        games::drain(&mut req);
        return Reply::error(400, "bad request");
    }
    if !slot_store::known_slot_state(root).is_some_and(|s| s.kid_mode == slot_store::KidMode::Off) {
        games::drain(&mut req);
        return Reply::Empty(403);
    }
    match (req.method.as_str(), &req.path[2..]) {
        ("GET", []) if req.body.is_empty() => {
            Reply::json(nas::status(root).json()).with_header("Cache-Control", "no-store")
        }
        ("POST", [action]) if action == "test" => {
            if req.headers.get("content-type").map(String::as_str) != Some("application/json") {
                games::drain(&mut req);
                return Reply::Empty(415);
            }
            answer(
                req.body
                    .read_all(MAX_BODY)
                    .map_err(|_| Fault::Address)
                    .and_then(|bytes| nas::connect(root, &bytes)),
            )
        }
        ("POST", [action]) if action == "copy" && req.body.is_empty() => answer(nas::request(root)),
        ("DELETE", []) if req.body.is_empty() => answer(nas::remove(root)),
        _ => {
            games::drain(&mut req);
            Reply::error(404, "not found")
        }
    }
}

fn answer(result: Result<(), Fault>) -> Reply {
    match result {
        Ok(()) => Reply::Empty(204),
        Err(error) => {
            let code = match error {
                Fault::Address => 422,
                Fault::Credentials => 422,
                Fault::Card => 500,
                Fault::Full => 507,
                _ => 502,
            };
            Reply::Json(
                code,
                serde_json::json!({ "error": error.code() }).to_string(),
            )
            .with_header("Cache-Control", "no-store")
        }
    }
}
