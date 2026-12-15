//! The RetroAchievements account, from a phone or a computer: `/achievements` is a small page
//! asking for the username and password, `/api/achievements` logs in with them. Only the token
//! the server hands back is kept, in `Config/retroachievements.toml`; the password is never
//! written down or logged.

use std::path::Path;

use super::http::{Body, Reply, Request};

const MAX_LOGIN: usize = 4 * 1024;

/// `GET /api/achievements`: the account in use. `POST`: logs in with `{username, password}`.
pub fn api(root: &Path, req: Request) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    match req.method.as_str() {
        "GET" => Reply::json(serde_json::json!({ "account": slot_achievements::account(root) })),
        "POST" => login(root, req.body),
        _ => Reply::error(405, "method not allowed"),
    }
}

fn login(root: &Path, body: Body) -> Reply {
    let Some(form) = body
        .read_all(MAX_LOGIN)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    else {
        return Reply::error(400, "bad request");
    };
    let field = |name: &str| form.get(name).and_then(|v| v.as_str()).unwrap_or("").trim();
    let (username, password) = (field("username"), field("password"));
    if username.is_empty() || password.is_empty() || username.len() > 64 {
        return Reply::error(400, "username and password are needed");
    }
    let version = crate::build_info::Build::current().version;
    match slot_achievements::login(root, version, username, password) {
        Ok(()) => {
            eprintln!("slot: achievements: signed in from the web page");
            crate::achievements::account_changed();
            Reply::json(serde_json::json!({ "account": username }))
        }
        Err(slot_achievements::LoginError::Refused) => {
            Reply::error(403, "RetroAchievements refused this username and password")
        }
        Err(slot_achievements::LoginError::Offline) => {
            Reply::error(503, "RetroAchievements could not be reached")
        }
        Err(slot_achievements::LoginError::Failed) => Reply::error(500, "the login failed"),
    }
}

/// `GET /achievements`: the page. It asks for the server's PIN too, kept like the main page's.
pub fn page() -> Reply {
    Reply::Html(PAGE.to_string())
}

const PAGE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Floppy · RetroAchievements</title>
<style>
  body { background: #2e3232; color: #f6f4ef; font: 16px/1.4 system-ui, sans-serif;
         display: flex; justify-content: center; margin: 0; padding: 32px 16px; }
  main { background: #a8aaaa; color: #363a3a; width: 100%; max-width: 360px; padding: 20px 24px;
         border-top: 4px solid #c9cccc; border-left: 4px solid #c9cccc;
         border-right: 4px solid #717679; border-bottom: 4px solid #717679; }
  h1 { font-size: 20px; margin: 0 0 4px; }
  h1 span { color: #7a5c32; }
  p { margin: 0 0 16px; font-size: 14px; }
  label { display: block; font-size: 13px; margin: 12px 0 4px; }
  input { box-sizing: border-box; width: 100%; padding: 8px; font-size: 16px; border: 2px solid #717679;
          background: #f6f4ef; color: #363a3a; }
  button { margin-top: 18px; width: 100%; padding: 10px; font-size: 16px; cursor: pointer;
           background: #bf9b62; color: #2e3232; border: 2px solid #7a5c32; }
  #said { margin-top: 14px; min-height: 1.4em; font-size: 14px; }
  .bad { color: #8a1f1f; }
</style>
</head>
<body>
<main>
  <h1><span>&#9733;</span> RetroAchievements</h1>
  <p id="account">Sign in with your retroachievements.org account. Floppy keeps only the token the
    server gives back, never your password.</p>
  <form id="form" autocomplete="on">
    <label for="pin">Floppy's PIN (shown on the console with the web server)</label>
    <input id="pin" inputmode="numeric" autocomplete="off" required>
    <label for="username">Username</label>
    <input id="username" autocomplete="username" required maxlength="64">
    <label for="password">Password</label>
    <input id="password" type="password" autocomplete="current-password" required>
    <button type="submit">Sign in</button>
  </form>
  <div id="said" role="status"></div>
</main>
<script>
  const $ = (id) => document.getElementById(id);
  const auth = () => ({ Authorization: 'Basic ' + btoa('slot:' + $('pin').value.trim()) });
  $('pin').value = new URLSearchParams(location.search).get('pin') || localStorage.getItem('slot_pin') || '';
  function say(text, bad) { $('said').textContent = text; $('said').className = bad ? 'bad' : ''; }
  async function account() {
    if (!$('pin').value) return;
    const r = await fetch('/api/achievements', { headers: auth() }).catch(() => null);
    if (!r || !r.ok) return;
    const { account } = await r.json();
    if (account) say('Signed in as ' + account + '.');
  }
  $('form').addEventListener('submit', async (e) => {
    e.preventDefault();
    say('Signing in...');
    const body = JSON.stringify({ username: $('username').value, password: $('password').value });
    const r = await fetch('/api/achievements', {
      method: 'POST', headers: { ...auth(), 'Content-Type': 'application/json' }, body,
    }).catch(() => null);
    $('password').value = '';
    if (!r) return say('Floppy could not be reached.', true);
    if (r.status === 401) return say('Wrong PIN.', true);
    const answer = await r.json().catch(() => ({}));
    if (!r.ok) return say(answer.error || 'The login failed.', true);
    localStorage.setItem('slot_pin', $('pin').value.trim());
    say('Signed in as ' + answer.account + '. Achievements are on.');
  });
  account();
</script>
</body>
</html>
"#;
