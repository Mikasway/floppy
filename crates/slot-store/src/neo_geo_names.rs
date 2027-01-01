//! The titles of the Neo Geo's FinalBurn Neo sets. FinalBurn Neo knows a game by the name of its
//! archive, so `blazstar.zip` cannot be called "Blazing Star" on the card: it is shown so here.
//! Only what is shown changes. Saves, states, labels and lists stay under the file's name.
//!
//! Source of the titles: MAME's Neo Geo software list, `hash/neogeo.xml`, dedicated to the public
//! domain by its header (`license:CC0-1.0`), https://github.com/mamedev/mame at commit
//! ef3d3237a0db82edac5eb73a81db2c0d32a115c3. The western title is kept where the list gives two,
//! and three Metal Slug and two King of Fighters lose their subtitle. Not in that list: `vliner`,
//! from MAME's `src/mame/snk/neogeo.cpp` (`license:BSD-3-Clause`) at the same commit, and the
//! three JAMMA boards (`ms5pcb`, `svcpcb`, `kf2k3pcb`), under the titles of their cartridges.
//!
//! What is in ( ) tells two versions of a game apart, as in any other file name of the card.

use std::path::Path;

use crate::{Cart, Platform};

impl Cart {
    /// The name to show, put in order and looked for: the file's, or the title of a Neo Geo set.
    /// A file the player named otherwise is no set, and keeps that name.
    pub fn name(&self) -> &str {
        shown_name(self.platform, &self.stem, &self.rom)
    }
}

pub(crate) fn shown_name<'a>(platform: Platform, stem: &'a str, rom: &Path) -> &'a str {
    match platform == Platform::NeoGeo && crate::archive::is_zip(rom) {
        true => title_of(stem).unwrap_or(stem),
        false => stem,
    }
}

/// [`Cart::name`] for a game only known by its console and file, as the lists keep it.
pub fn name_on_card<'a>(root: &Path, platform: Platform, stem: &'a str) -> &'a str {
    let title = (platform == Platform::NeoGeo).then(|| title_of(stem)).flatten();
    let unpacked = || root.join("Games").join(platform.dir_name()).join(format!("{stem}.neo")).is_file();
    title.filter(|_| !unpacked()).unwrap_or(stem)
}

fn title_of(set: &str) -> Option<&'static str> {
    let set = set.to_ascii_lowercase();
    TITLES.binary_search_by(|(name, _)| (*name).cmp(&set)).ok().map(|at| TITLES[at].1)
}

/// In the order of the sets' names.
#[rustfmt::skip]
const TITLES: [(&str, &str); 277] = [
    ("19yy", "19YY - Ichikyo Wai Wai"),
    ("2020bb", "2020 Super Baseball"),
    ("2020bba", "2020 Super Baseball (set 2)"),
    ("2020bbh", "2020 Super Baseball (set 3)"),
    ("3countb", "3 Count Bout"),
    ("alpham2", "Alpha Mission II"),
    ("alpham2p", "Alpha Mission II (prototype)"),
    ("androdun", "Andro Dunos"),
    ("aodk", "Aggressors of Dark Kombat"),
    ("aof", "Art of Fighting"),
    ("aof2", "Art of Fighting 2"),
    ("aof2a", "Art of Fighting 2 (NGH-056)"),
    ("aof3", "Art of Fighting 3 - The Path of the Warrior"),
    ("aof3k", "Art of Fighting 3 - The Path of the Warrior (Korean release)"),
    ("b2b", "Bang Bang Busters"),
    ("bakatono", "Bakatonosama Mahjong Manyuuki"),
    ("bangbead", "Bang Bead"),
    ("bjourney", "Blue's Journey"),
    ("bjourneyh", "Blue's Journey (ALH-001)"),
    ("blazstar", "Blazing Star"),
    ("breakers", "Breakers"),
    ("breakrev", "Breakers Revenge"),
    ("bstars", "Baseball Stars Professional"),
    ("bstars2", "Baseball Stars 2"),
    ("bstarsh", "Baseball Stars Professional (NGH-002)"),
    ("burningf", "Burning Fight"),
    ("burningfh", "Burning Fight (NGH-018, US)"),
    ("crswd2bl", "Crossed Swords 2"),
    ("crsword", "Crossed Swords"),
    ("ct2k3sa", "Crouching Tiger Hidden Dragon 2003 Super Plus (hack of The King of Fighters 2001, alternate)"),
    ("ct2k3sp", "Crouching Tiger Hidden Dragon 2003 Super Plus (hack of The King of Fighters 2001)"),
    ("cthd2003", "Crouching Tiger Hidden Dragon 2003 (hack of The King of Fighters 2001)"),
    ("ctomaday", "Captain Tomaday"),
    ("cyberlip", "Cyber-Lip"),
    ("diggerma", "Digger Man"),
    ("doubledr", "Double Dragon"),
    ("dragonsh", "Dragon's Heaven"),
    ("eightman", "Eight Man"),
    ("fatfursp", "Fatal Fury Special"),
    ("fatfurspa", "Fatal Fury Special (NGM-058 ~ NGH-058, set 2)"),
    ("fatfury1", "Fatal Fury - King of Fighters"),
    ("fatfury2", "Fatal Fury 2"),
    ("fatfury3", "Fatal Fury 3 - Road to the Final Victory"),
    ("fbfrenzy", "Football Frenzy"),
    ("fightfev", "Fight Fever"),
    ("fightfeva", "Fight Fever (set 2)"),
    ("flipshot", "Flip Shot"),
    ("froman2b", "Idol Mahjong Final Romance 2"),
    ("fswords", "Fighters Swords (Korean release of Samurai Shodown III)"),
    ("galaxyfg", "Galaxy Fight - Universal Warriors"),
    ("ganryu", "Ganryu"),
    ("garou", "Garou - Mark of the Wolves"),
    ("garoubl", "Garou - Mark of the Wolves (bootleg)"),
    ("garouh", "Garou - Mark of the Wolves (NGM-2530 ~ NGH-2530)"),
    ("garouha", "Garou - Mark of the Wolves (NGH-2530)"),
    ("garoup", "Garou - Mark of the Wolves (prototype)"),
    ("ghostlop", "Ghostlop"),
    ("gladmort", "GladMort"),
    ("goalx3", "Goal! Goal! Goal!"),
    ("gowcaizr", "Voltage Fighter - Gowcaizer"),
    ("gpilots", "Ghost Pilots"),
    ("gpilotsh", "Ghost Pilots (NGH-020, US)"),
    ("gururin", "Gururin"),
    ("hypernoid", "Hypernoid"),
    ("ironclad", "Choutetsu Brikin'ger"),
    ("ironclado", "Choutetsu Brikin'ger (prototype, bootleg)"),
    ("irrmaze", "The Irritating Maze"),
    ("janshin", "Janshin Densetsu - Quest of Jongmaster"),
    ("jockeygp", "Jockey Grand Prix"),
    ("jockeygpa", "Jockey Grand Prix (set 2)"),
    ("joyjoy", "Puzzled"),
    ("kabukikl", "Far East of Eden - Kabuki Klash"),
    ("karnovr", "Karnov's Revenge"),
    ("kf2k2mp", "The King of Fighters 2002 Magic Plus (bootleg)"),
    ("kf2k2mp2", "The King of Fighters 2002 Magic Plus II (bootleg)"),
    ("kf2k2pla", "The King of Fighters 2002 Plus (bootleg set 2)"),
    ("kf2k2pls", "The King of Fighters 2002 Plus (bootleg set 1)"),
    ("kf2k3bl", "The King of Fighters 2003 (bootleg, set 1)"),
    ("kf2k3bla", "The King of Fighters 2003 (bootleg, set 2)"),
    ("kf2k3pcb", "The King of Fighters 2003 (JAMMA PCB)"),
    ("kf2k3pl", "The King of Fighters 2004 Plus (bootleg of The King of Fighters 2003)"),
    ("kf2k3upl", "The King of Fighters 2004 Ultra Plus (bootleg of The King of Fighters 2003)"),
    ("kf2k5uni", "The King of Fighters 10th Anniversary 2005 Unique (bootleg of The King of Fighters 2002)"),
    ("kizuna", "Kizuna Encounter - Super Tag Battle"),
    ("kof10th", "The King of Fighters 10th Anniversary (bootleg of The King of Fighters 2002)"),
    ("kof2000", "The King of Fighters 2000"),
    ("kof2000n", "The King of Fighters 2000 (not encrypted)"),
    ("kof2001", "The King of Fighters 2001"),
    ("kof2001h", "The King of Fighters 2001 (NGH-2621)"),
    ("kof2002", "The King of Fighters 2002"),
    ("kof2002b", "The King of Fighters 2002 (bootleg)"),
    ("kof2003", "The King of Fighters 2003"),
    ("kof2003h", "The King of Fighters 2003 (NGH-2710)"),
    ("kof2k4se", "The King of Fighters Special Edition 2004 (bootleg of The King of Fighters 2002)"),
    ("kof94", "The King of Fighters '94"),
    ("kof95", "The King of Fighters '95"),
    ("kof95a", "The King of Fighters '95 (NGM-084, alt board)"),
    ("kof95h", "The King of Fighters '95 (NGH-084)"),
    ("kof96", "The King of Fighters '96"),
    ("kof96a", "The King of Fighters '96 (bug fix revision)"),
    ("kof96h", "The King of Fighters '96 (NGH-214)"),
    ("kof97", "The King of Fighters '97"),
    ("kof97h", "The King of Fighters '97 (NGH-2320)"),
    ("kof97k", "The King of Fighters '97 (Korean release)"),
    ("kof97oro", "The King of Fighters '97 Chongchu Jianghu Plus 2003 (bootleg)"),
    ("kof97pls", "The King of Fighters '97 Plus (bootleg)"),
    ("kof98", "The King of Fighters '98"),
    ("kof98a", "The King of Fighters '98 (NGM-2420, alt board)"),
    ("kof98h", "The King of Fighters '98 (NGH-2420)"),
    ("kof98k", "The King of Fighters '98 (Korean board, set 1)"),
    ("kof98ka", "The King of Fighters '98 (Korean board, set 2)"),
    ("kof99", "The King of Fighters '99"),
    ("kof99e", "The King of Fighters '99 (earlier)"),
    ("kof99h", "The King of Fighters '99 (NGH-2510)"),
    ("kof99k", "The King of Fighters '99 (Korean release)"),
    ("kof99ka", "The King of Fighters '99 (Korean release, non-encrypted program)"),
    ("kof99p", "The King of Fighters '99 (prototype)"),
    ("kog", "King of Gladiator (bootleg of The King of Fighters '97)"),
    ("kotm", "King of the Monsters"),
    ("kotm2", "King of the Monsters 2 - The Next Thing"),
    ("kotm2a", "King of the Monsters 2 - The Next Thing (older)"),
    ("kotmh", "King of the Monsters (set 2)"),
    ("lans2004", "Lansquenet 2004 (bootleg of Shock Troopers - 2nd Squad)"),
    ("lastblad", "The Last Blade"),
    ("lastbladh", "The Last Blade (NGH-2340)"),
    ("lastbld2", "The Last Blade 2"),
    ("lasthope", "Last Hope"),
    ("lastsold", "The Last Soldier (Korean release of The Last Blade)"),
    ("lbowling", "League Bowling"),
    ("legendos", "Legend of Success Joe"),
    ("looptris", "Looptris"),
    ("looptrsp", "Looptris Plus"),
    ("lresort", "Last Resort"),
    ("magdrop2", "Magical Drop II"),
    ("magdrop3", "Magical Drop III"),
    ("maglord", "Magician Lord"),
    ("maglordh", "Magician Lord (NGH-005)"),
    ("mahretsu", "Mahjong Kyo Retsuden"),
    ("marukodq", "Chibi Maruko-chan: Maruko Deluxe Quiz"),
    ("matrim", "Matrimelee"),
    ("matrimbl", "Matrimelee (bootleg)"),
    ("miexchng", "Money Puzzle Exchanger"),
    ("minasan", "Minasan no Okagesamadesu! Dai Sugoroku Taikai"),
    ("moshougi", "Shougi no Tatsujin - Master of Shougi"),
    ("ms4plus", "Metal Slug 4 Plus (bootleg)"),
    ("ms5pcb", "Metal Slug 5 (JAMMA PCB)"),
    ("ms5plus", "Metal Slug 5 Plus (bootleg)"),
    ("mslug", "Metal Slug"),
    ("mslug2", "Metal Slug 2"),
    ("mslug3", "Metal Slug 3"),
    ("mslug3b6", "Metal Slug 6 (bootleg of Metal Slug 3)"),
    ("mslug3h", "Metal Slug 3 (NGH-2560)"),
    ("mslug4", "Metal Slug 4"),
    ("mslug4h", "Metal Slug 4 (NGH-2630)"),
    ("mslug5", "Metal Slug 5"),
    ("mslug5b", "Metal Slug 5 (bootleg)"),
    ("mslug5h", "Metal Slug 5 (NGH-2680)"),
    ("mslugx", "Metal Slug X"),
    ("mutnat", "Mutation Nation"),
    ("nam1975", "NAM-1975"),
    ("nblktiger", "NeoBlack Tiger"),
    ("ncombat", "Ninja Combat"),
    ("ncombath", "Ninja Combat (NGH-009)"),
    ("ncommand", "Ninja Commando"),
    ("neobombe", "Neo Bomberman"),
    ("neocup98", "Neo-Geo Cup '98 - The Road to the Victory"),
    ("neodrift", "Neo Drift Out - New Technology"),
    ("neomrdo", "Neo Mr. Do!"),
    ("neotris", "NeoTRIS"),
    ("ninjamas", "Ninja Master's - Haoh-ninpo-cho"),
    ("nitd", "Nightmare in the Dark"),
    ("nitdbl", "Nightmare in the Dark (bootleg)"),
    ("overtop", "Over Top"),
    ("panicbom", "Panic Bomber"),
    ("pbobbl2n", "Puzzle Bobble 2"),
    ("pbobblen", "Puzzle Bobble"),
    ("pbobblenb", "Puzzle Bobble (Neo-Geo, bootleg)"),
    ("pgoal", "Pleasure Goal"),
    ("pnyaa", "Pochi and Nyaa"),
    ("pnyaaa", "Pochi and Nyaa (Ver 2.00)"),
    ("popbounc", "Pop 'n Bounce"),
    ("preisle2", "Prehistoric Isle 2"),
    ("pspikes2", "Power Spikes II"),
    ("pulstar", "Pulstar"),
    ("puzzldpr", "Puzzle De Pon! R!"),
    ("puzzledp", "Puzzle De Pon!"),
    ("quizdai2", "Quiz Meitantei Neo & Geo - Quiz Daisousa Sen Part 2"),
    ("quizdais", "Quiz Daisousa Sen - The Last Count Down"),
    ("quizdaisk", "Quiz Salibtamjeong - The Last Count Down (Korean localized Quiz Daisousa Sen)"),
    ("quizkof", "Quiz King of Fighters"),
    ("quizkofk", "Quiz King of Fighters (Korea)"),
    ("ragnagrd", "Ragnagard"),
    ("rbff1", "Real Bout Fatal Fury"),
    ("rbff1a", "Real Bout Fatal Fury (bug fix revision)"),
    ("rbff1k", "Real Bout Fatal Fury (Korean release)"),
    ("rbff1ka", "Real Bout Fatal Fury (Korean release, bug fix revision)"),
    ("rbff2", "Real Bout Fatal Fury 2 - The Newcomers"),
    ("rbff2h", "Real Bout Fatal Fury 2 - The Newcomers (NGH-2400)"),
    ("rbff2k", "Real Bout Fatal Fury 2 - The Newcomers (Korean release)"),
    ("rbffspec", "Real Bout Fatal Fury Special"),
    ("rbffspeck", "Real Bout Fatal Fury Special (Korean release)"),
    ("ridhero", "Riding Hero"),
    ("ridheroh", "Riding Hero (set 2)"),
    ("roboarmy", "Robo Army"),
    ("roboarmya", "Robo Army (NGM-032 ~ NGH-032)"),
    ("rotd", "Rage of the Dragons"),
    ("rotdh", "Rage of the Dragons (NGH-2640?)"),
    ("s1945p", "Strikers 1945 Plus"),
    ("samsh5sp", "Samurai Shodown V Special"),
    ("samsh5sph", "Samurai Shodown V Special (NGH-2720, 2nd release, less censored)"),
    ("samsh5spho", "Samurai Shodown V Special (NGH-2720, 1st release, censored)"),
    ("samsho", "Samurai Shodown"),
    ("samsho2", "Samurai Shodown II"),
    ("samsho2k", "Saulabi Spirits (Korean release of Samurai Shodown II, set 1)"),
    ("samsho2ka", "Saulabi Spirits (Korean release of Samurai Shodown II, set 2)"),
    ("samsho3", "Samurai Shodown III"),
    ("samsho3h", "Samurai Shodown III (NGH-087)"),
    ("samsho4", "Samurai Shodown IV - Amakusa's Revenge"),
    ("samsho4k", "Paewang Jeonseol (Korean censored Samurai Shodown IV)"),
    ("samsho5", "Samurai Shodown V"),
    ("samsho5a", "Samurai Shodown V (NGM-2700, set 2)"),
    ("samsho5b", "Samurai Shodown V (bootleg)"),
    ("samsho5h", "Samurai Shodown V (NGH-2700)"),
    ("samshoh", "Samurai Shodown (NGH-045)"),
    ("savagere", "Savage Reign"),
    ("sbp", "Super Bubble Pop"),
    ("sdodgeb", "Super Dodge Ball"),
    ("sengoku", "Sengoku"),
    ("sengoku2", "Sengoku 2"),
    ("sengoku3", "Sengoku 3"),
    ("sengoku3a", "Sengoku 3 (set 2)"),
    ("sengokuh", "Sengoku (NGH-017, US)"),
    ("shocktr2", "Shock Troopers - 2nd Squad"),
    ("shocktro", "Shock Troopers"),
    ("shocktroa", "Shock Troopers (set 2)"),
    ("socbrawl", "Soccer Brawl"),
    ("socbrawlh", "Soccer Brawl (NGH-031)"),
    ("sonicwi2", "Aero Fighters 2"),
    ("sonicwi3", "Aero Fighters 3"),
    ("spinmast", "Spin Master"),
    ("ssideki", "Super Sidekicks"),
    ("ssideki2", "Super Sidekicks 2 - The World Championship"),
    ("ssideki3", "Super Sidekicks 3 - The Next Glory"),
    ("ssideki4", "The Ultimate 11 - The SNK Football Championship"),
    ("stakwin", "Stakes Winner"),
    ("stakwin2", "Stakes Winner 2"),
    ("strhoop", "Street Hoop"),
    ("superspy", "The Super Spy"),
    ("svc", "SNK vs. Capcom - SVC Chaos"),
    ("svcboot", "SNK vs. Capcom - SVC Chaos (bootleg)"),
    ("svcpcb", "SNK vs. Capcom - SVC Chaos (JAMMA PCB)"),
    ("svcplus", "SNK vs. Capcom - SVC Chaos Plus (bootleg, set 1)"),
    ("svcplusa", "SNK vs. Capcom - SVC Chaos Plus (bootleg, set 2)"),
    ("svcsplus", "SNK vs. Capcom - SVC Chaos Super Plus (bootleg)"),
    ("tophuntr", "Top Hunter - Roddy & Cathy"),
    ("tophuntrh", "Top Hunter - Roddy & Cathy (NGH-046)"),
    ("totc", "Treasures of The Caribbean"),
    ("tpgolf", "Top Player's Golf"),
    ("trally", "Thrash Rally"),
    ("turfmast", "Neo Turf Masters"),
    ("twinspri", "Twinkle Star Sprites"),
    ("twsoc96", "Tecmo World Soccer '96"),
    ("viewpoin", "Viewpoint"),
    ("violentv", "Violent Vengeance"),
    ("vliner", "V-Liner"),
    ("wakuwak7", "Waku Waku 7"),
    ("wh1", "World Heroes"),
    ("wh1h", "World Heroes (ALH-005)"),
    ("wh1ha", "World Heroes (set 3)"),
    ("wh2", "World Heroes 2"),
    ("wh2h", "World Heroes 2 (ALH-006)"),
    ("wh2j", "World Heroes 2 Jet"),
    ("whp", "World Heroes Perfect"),
    ("wjammers", "Windjammers"),
    ("zedblade", "Zed Blade"),
    ("zintrckb", "Zintrick"),
    ("zupapa", "Zupapa!"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn cart(platform: Platform, file: &str) -> Cart {
        let rom = Path::new("Games").join(platform.dir_name()).join(file);
        Cart {
            platform,
            stem: rom.file_stem().unwrap().to_str().unwrap().into(),
            rom,
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn the_sets_are_in_order_and_no_two_have_one_title() {
        assert!(TITLES.windows(2).all(|w| w[0].0 < w[1].0));
        let titles: std::collections::HashSet<_> = TITLES.iter().map(|t| t.1).collect();
        assert_eq!(titles.len(), TITLES.len());
    }

    #[test]
    fn only_an_archive_of_the_neo_geo_named_as_a_set_has_a_title() {
        for (platform, file, name) in [
            (Platform::NeoGeo, "BLAZSTAR.zip", "Blazing Star"),
            (Platform::NeoGeo, "kof98.ZIP", "The King of Fighters '98"),
            (Platform::NeoGeo, "mslug3h.zip", "Metal Slug 3 (NGH-2560)"),
            (Platform::NeoGeo, "My Blazing Star.zip", "My Blazing Star"),
            (Platform::NeoGeo, "garou.neo", "garou"),
            (Platform::NeoGeo, "Blazing Star (World).neo", "Blazing Star (World)"),
            (Platform::Gba, "garou.zip", "garou"),
        ] {
            assert_eq!(cart(platform, file).name(), name, "{file}");
        }
    }

    #[test]
    fn a_game_of_a_list_is_named_as_on_the_shelf() {
        let card = tempfile::tempdir().unwrap();
        let games = card.path().join("Games/NEOGEO");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("garou.neo"), b"x").unwrap();
        let name = |platform, stem| name_on_card(card.path(), platform, stem);
        assert_eq!(name(Platform::NeoGeo, "BLAZSTAR"), "Blazing Star");
        assert_eq!(name(Platform::NeoGeo, "garou"), "garou");
        assert_eq!(name(Platform::Gba, "blazstar"), "blazstar");
    }
}
