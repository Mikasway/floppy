//! The search's own thread: it sorts the wall's games, reads their titles and looks through
//! them, so that a big card never holds a frame. The wall is sent again only when it changed.

use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread::ThreadId;
use std::time::Instant;

use slot_store::{sort_key, Cart, TitleIndex};

use crate::search::Found;

/// The games in the order they show, each once, and their titles read.
struct Wall {
    games: Vec<Found>,
    titles: TitleIndex,
    by: ThreadId,
}

impl Wall {
    fn read(games: Vec<Found>) -> Wall {
        let games: BTreeMap<_, Found> = games
            .into_iter()
            .map(|g| ((sort_key(&g.stem), g.platform as u8, g.stem.clone()), g))
            .collect();
        let games: Vec<Found> = games.into_values().collect();
        Wall {
            titles: TitleIndex::new(games.iter().map(|g| g.stem.as_str())),
            games,
            by: std::thread::current().id(),
        }
    }
}

enum Job {
    Read(Vec<Found>, u64),
    Find(String),
}

pub struct Answer {
    pub text: String,
    pub games: Vec<Found>,
    /// The mark of the wall they were found on.
    pub mark: u64,
    /// How many walls were read so far, and the thread that read the last.
    pub read: (usize, ThreadId),
}

pub struct Finder {
    jobs: Sender<Job>,
    answers: Receiver<Answer>,
    /// The mark of the wall last sent.
    wall: Option<u64>,
}

/// What tells one wall from another: its games, where they are and what is said of them.
pub fn mark<'a>(wall: impl Iterator<Item = &'a Cart>) -> u64 {
    let mut hasher = DefaultHasher::new();
    for cart in wall {
        (cart.platform as u8, &cart.stem, &cart.tags).hash(&mut hasher);
    }
    hasher.finish()
}

fn work(jobs: Receiver<Job>, answers: Sender<Answer>) {
    let mut wall = Wall::read(Vec::new());
    let mut mark = 0;
    let mut walls = 0;
    for job in jobs {
        let start = Instant::now();
        let ms = || start.elapsed().as_secs_f32() * 1_000.0;
        match job {
            Job::Read(games, of) => {
                wall = Wall::read(games);
                mark = of;
                walls += 1;
                eprintln!("slot: search: {} games read in {:.1} ms", wall.games.len(), ms());
            }
            Job::Find(text) => {
                let found = wall.titles.find(&text);
                let games: Vec<Found> = found.into_iter().map(|at| wall.games[at].clone()).collect();
                eprintln!("slot: search: {} found in {:.1} ms", games.len(), ms());
                let read = (walls, wall.by);
                if answers.send(Answer { text, games, mark, read }).is_err() {
                    return;
                }
            }
        }
    }
}

impl Finder {
    pub fn spawn() -> std::io::Result<Finder> {
        let (jobs, job_rx) = channel();
        let (answer_tx, answers) = channel();
        std::thread::Builder::new()
            .name("search".into())
            .spawn(move || work(job_rx, answer_tx))?;
        Ok(Finder {
            jobs,
            answers,
            wall: None,
        })
    }

    /// Hands the wall over, unless it is the one the thread already has.
    pub fn read<'a>(&mut self, wall: impl Iterator<Item = &'a Cart> + Clone) {
        let mark = mark(wall.clone());
        if self.wall == Some(mark) {
            return;
        }
        let start = Instant::now();
        let games: Vec<Found> = wall.map(Found::of).collect();
        let count = games.len();
        let _ = self.jobs.send(Job::Read(games, mark));
        self.wall = Some(mark);
        let ms = start.elapsed().as_secs_f32() * 1_000.0;
        eprintln!("slot: search: {count} games handed over in {ms:.1} ms");
    }

    pub fn ask(&self, text: String) {
        let _ = self.jobs.send(Job::Find(text));
    }

    pub fn answer(&self) -> Result<Answer, TryRecvError> {
        self.answers.try_recv()
    }
}
