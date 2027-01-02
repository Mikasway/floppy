//! Downloads a picture a front card names. Nothing but the address asked is followed, and a picture
//! that is gone is told from a server that refuses and from a network that went away.

use std::io::Read;

use super::front_card::MAX_BYTES;
use super::jobs::{body_fail, lost};
use crate::update::{self, UpdateFail};

/// `Download` when the picture is gone, `Checksum` when it is too heavy to be the card's, `Bad` when
/// the server refuses or sends elsewhere; the rest is the network.
pub fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, UpdateFail> {
    let response = agent
        .get(url)
        .config()
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| update::request_fail(&e))?;
    match response.status().as_u16() {
        200 => {}
        404 | 410 => return Err(UpdateFail::Download),
        _ => return Err(UpdateFail::Bad),
    }
    let mut body = Vec::new();
    // ureq drops a body of exactly its limit.
    let limit = MAX_BYTES + 1;
    let read = response.into_body().into_with_config().limit(limit).reader().read_to_end(&mut body);
    match read.map_err(|e| body_fail(&e, UpdateFail::Offline)) {
        Ok(_) => Ok(body),
        Err(UpdateFail::Download) => Err(UpdateFail::Checksum),
        Err(e) => Err(e),
    }
}

/// The picture from the first address, from the second only if the first has it no more. `left` is
/// set once a server refuses: no other picture is asked for in that pass. Err only when the network
/// went away.
pub fn picture(
    urls: &[String; 2],
    left: &mut bool,
    pin: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    if *left {
        return Ok(None);
    }
    for url in urls {
        match pin(url) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if lost(&e) => return Err(e),
            Err(UpdateFail::Download) => {}
            Err(UpdateFail::Checksum) => return Ok(None),
            Err(_) => {
                *left = true;
                return Ok(None);
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// A local server that gives each path its answer, and the paths it was asked for.
    fn serve(answers: &'static [(&'static str, &'static str, usize)]) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = first.split(' ').nth(1).unwrap_or_default().to_string();
                let (_, head, len) = answers.iter().find(|(p, ..)| *p == path).expect("a known path");
                seen.lock().unwrap().push(path);
                let mut out = &stream;
                let _ = write!(out, "HTTP/1.1 {head}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
                let _ = out.write_all(&vec![7; *len]);
            }
        });
        (base, asked)
    }

    fn agent() -> ureq::Agent {
        update::agent(Duration::from_secs(20))
    }

    fn two(base: &str, first: &str, second: &str) -> [String; 2] {
        [format!("{base}{first}"), format!("{base}{second}")]
    }

    const MOST: usize = MAX_BYTES as usize;

    #[test]
    fn each_answer_is_told_from_the_others_and_no_redirect_is_followed() {
        let (base, asked) = serve(&[
            ("/good", "200 OK", 5),
            ("/most", "200 OK", MOST),
            ("/heavy", "200 OK", MOST + 1),
            ("/moved", "302 Found\r\nLocation: /good", 0),
            ("/gone", "404 Not Found", 0),
            ("/gone-for-good", "410 Gone", 0),
            ("/forbidden", "403 Forbidden", 0),
            ("/slow-down", "429 Too Many Requests", 0),
            ("/down", "503 Service Unavailable", 0),
        ]);
        let ask = |path: &str| get(&agent(), &format!("{base}{path}"));
        assert_eq!(ask("/good"), Ok(vec![7; 5]));
        assert_eq!(ask("/most").map(|b| b.len()), Ok(MOST));
        assert_eq!(ask("/heavy"), Err(UpdateFail::Checksum));
        asked.lock().unwrap().clear();
        assert_eq!(ask("/moved"), Err(UpdateFail::Bad));
        assert_eq!(*asked.lock().unwrap(), ["/moved"]);
        for gone in ["/gone", "/gone-for-good"] {
            assert_eq!(ask(gone), Err(UpdateFail::Download), "{gone}");
        }
        for refused in ["/forbidden", "/slow-down", "/down"] {
            assert_eq!(ask(refused), Err(UpdateFail::Bad), "{refused}");
        }
    }

    #[test]
    fn a_server_that_is_not_there_is_the_network() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}/a");
        assert_eq!(get(&agent(), &url), Err(UpdateFail::Offline));
        let pin = |url: &str| get(&agent(), url);
        let mut left = false;
        assert_eq!(picture(&[url.clone(), url], &mut left, &pin), Err(UpdateFail::Offline));
        assert!(!left);
    }

    #[test]
    fn only_a_picture_that_is_gone_is_asked_for_elsewhere() {
        let (base, asked) = serve(&[
            ("/good", "200 OK", 5),
            ("/gone", "404 Not Found", 0),
            ("/heavy", "200 OK", MOST + 1),
            ("/slow-down", "429 Too Many Requests", 0),
        ]);
        let pin = |url: &str| get(&agent(), url);
        let mut left = false;
        let mut ask = |first| {
            let got = picture(&two(&base, first, "/good"), &mut left, &pin).unwrap();
            (got.is_some(), std::mem::take(&mut *asked.lock().unwrap()))
        };
        assert_eq!(ask("/gone"), (true, vec!["/gone".into(), "/good".into()]));
        assert_eq!(ask("/heavy"), (false, vec!["/heavy".into()]));
        assert_eq!(ask("/slow-down"), (false, vec!["/slow-down".into()]));
        assert_eq!(ask("/good"), (false, vec![]), "left alone for the rest of the pass");
    }
}
