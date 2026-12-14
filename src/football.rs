//! Football: your favourite team and the clubs, national teams and leagues you follow, from
//! ESPN's public scoreboard API (free, no key). One thread fetches fixtures, results, live
//! scores and league tables; the island gets a snapshot whenever something changes, plus the
//! moments worth a card (kick-off soon, kick-off, goals, red cards, half-time, full time).
//!
//! What you follow is saved in `football.json` beside the settings.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calendar::{self, Date};
use crate::events::{self, Art, Event};
use crate::util;

pub(crate) const HOST: &str = "site.api.espn.com";
const SITE: &str = "/apis/site/v2/sports/soccer";
/// Fixtures, results and tables: looked at again this often.
const FULL_EVERY: Duration = Duration::from_secs(20 * 60);
/// A followed match on now (or about to start): its scoreboard this often.
const LIVE_EVERY: Duration = Duration::from_secs(30);
/// The card before your favourite team kicks off, this many minutes ahead.
const SOON_MIN: i64 = 15;
/// Matches kept: from a week back to six weeks ahead.
const KEEP_BACK: i64 = 8 * 86_400;
/// Your teams' results go back further, for their form (the last five).
const KEEP_TEAM_BACK: i64 = 60 * 86_400;
const KEEP_AHEAD: i64 = 45 * 86_400;
/// A followed league's whole season (every fixture and result) is read again this often.
const SEASON_EVERY: Duration = Duration::from_secs(6 * 3600);

// ---------- sports ----------

/// A sport the island can follow: ESPN's name for it, what it's called here, and its icon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sport {
    pub key: &'static str,
    pub name: &'static str,
    pub glyph: &'static str,
}

/// Every sport ESPN keeps scores for that the island follows.
pub const SPORTS: [Sport; 15] = [
    Sport { key: "soccer", name: "Football", glyph: "\u{f1e3}" },
    Sport { key: "cricket", name: "Cricket", glyph: "\u{f0d6d}" },
    Sport { key: "australian-football", name: "AFL", glyph: "\u{f025e}" },
    Sport { key: "rugby-league", name: "Rugby league", glyph: "\u{f0d99}" },
    Sport { key: "rugby", name: "Rugby union", glyph: "\u{f0d99}" },
    Sport { key: "basketball", name: "Basketball", glyph: "\u{f0806}" },
    Sport { key: "football", name: "American football", glyph: "\u{f025d}" },
    Sport { key: "baseball", name: "Baseball", glyph: "\u{f0852}" },
    Sport { key: "hockey", name: "Ice hockey", glyph: "\u{f087a}" },
    Sport { key: "tennis", name: "Tennis", glyph: "\u{f0507}" },
    Sport { key: "golf", name: "Golf", glyph: "\u{f0823}" },
    Sport { key: "racing", name: "Motor racing", glyph: "\u{f0d93}" },
    Sport { key: "mma", name: "MMA", glyph: "\u{f0b65}" },
    Sport { key: "lacrosse", name: "Lacrosse", glyph: "\u{f09b6}" },
    Sport { key: "volleyball", name: "Volleyball", glyph: "\u{f09b4}" },
];

/// How a sport's games are played: team against team, player against player (tennis, MMA),
/// or a whole field at once (golf, motor racing).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Team,
    Duel,
    Field,
}

pub fn kind(sport: &str) -> Kind {
    match sport {
        "tennis" | "mma" => Kind::Duel,
        "golf" | "racing" => Kind::Field,
        _ => Kind::Team,
    }
}

/// Sports whose ids are the same in every competition: cricket's teams, and players.
fn global_ids(sport: &str) -> bool {
    sport == "cricket" || kind(sport) != Kind::Team
}

/// The sport a league's slug belongs to: football's are bare ("eng.1"), the rest carry
/// theirs ("basketball/nba").
pub fn sport_of(slug: &str) -> &str {
    match slug.split_once('/') {
        Some((s, _)) => s,
        None => "soccer",
    }
}

/// The sport a team (or player) plays: its id carries it, as "basketball/nba:13" or
/// "tennis:3782"; football's are bare.
pub fn team_sport(id: &str) -> &str {
    match id.split_once(':') {
        Some((league, _)) if league.contains('/') => sport_of(league),
        Some((sport, _)) => sport,
        None => "soccer",
    }
}

/// A league's place in ESPN's paths: "soccer/eng.1", "basketball/nba".
pub(crate) fn api_path(slug: &str) -> String {
    if slug.contains('/') {
        slug.to_string()
    } else {
        format!("soccer/{slug}")
    }
}

/// A team's id here. ESPN numbers teams per sport (and per league), so outside football the
/// id carries its league: "basketball/nba:13".
pub fn team_key(league: &str, raw: &str) -> String {
    if raw.is_empty() || raw.contains(':') || !league.contains('/') {
        return raw.to_string();
    }
    let sport = sport_of(league);
    // Cricket's teams and every player keep one number wherever they play.
    if global_ids(sport) {
        format!("{sport}:{raw}")
    } else {
        format!("{league}:{raw}")
    }
}

/// Where a team's own schedule is, and its number there.
fn team_parts(id: &str) -> (String, &str) {
    match id.split_once(':') {
        Some((league, raw)) => (league.to_string(), raw),
        None => ("soccer/all".to_string(), id),
    }
}

/// Logos ESPN names alongside teams (some sports' can't be found from the number alone).
fn logos() -> &'static Mutex<HashMap<String, String>> {
    static L: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remember where a team's logo is: the path on ESPN's image server.
fn note_logo(id: &str, href: &str) {
    if let Some(p) = image_path(href) {
        if let Ok(mut m) = logos().lock() {
            m.entry(id.to_string()).or_insert(p);
        }
    }
}

/// "https://a.espncdn.com/i/teamlogos/afl/500/syd.png" (or a combiner link) → "/i/teamlogos/afl/500/syd.png".
fn image_path(href: &str) -> Option<String> {
    let p = match href.split_once("img=") {
        Some((_, rest)) => rest.split('&').next().unwrap_or(rest).to_string(),
        None => href.split_once(".com").map(|(_, p)| p.to_string())?,
    };
    (p.starts_with('/') && !p.contains("/icons/") && !p.contains("ESPN-icon")).then_some(p)
}

// ---------- what you follow ----------

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct TeamRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub abbr: String,
    /// The league it usually plays in (ESPN's slug, e.g. "eng.1").
    #[serde(default)]
    pub league: String,
    /// A country's national team rather than a club.
    #[serde(default)]
    pub national: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct LeagueRef {
    pub slug: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Follows {
    /// The one team that matters most: it gets the big card and every update.
    pub favourite: Option<TeamRef>,
    /// Clubs and national teams you follow besides it.
    pub teams: Vec<TeamRef>,
    /// Leagues and cups you follow: their matches and their full table.
    pub leagues: Vec<LeagueRef>,
}

impl Follows {
    fn path() -> PathBuf {
        util::config_dir().join("football.json")
    }

    pub fn load() -> Follows {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), s);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.favourite.is_none() && self.teams.is_empty() && self.leagues.is_empty()
    }

    pub fn is_favourite(&self, id: &str) -> bool {
        self.favourite.as_ref().is_some_and(|t| t.id == id)
    }

    pub fn follows_team(&self, id: &str) -> bool {
        self.is_favourite(id) || self.teams.iter().any(|t| t.id == id)
    }

    /// One of your teams plays in it, or one of your players is in its field.
    pub fn in_match(&self, m: &Match) -> bool {
        self.follows_team(&m.home.id) || self.follows_team(&m.away.id) || m.field.iter().any(|p| self.follows_team(&p.id))
    }

    pub fn follows_league(&self, slug: &str) -> bool {
        self.leagues.iter().any(|l| l.slug == slug)
    }

    /// The favourite first, then the rest.
    pub fn all_teams(&self) -> Vec<TeamRef> {
        self.favourite.iter().chain(self.teams.iter()).cloned().collect()
    }

    /// Make this the favourite. The old favourite stays followed.
    pub fn set_favourite(&mut self, t: TeamRef) {
        self.teams.retain(|x| x.id != t.id);
        if let Some(old) = self.favourite.replace(t) {
            if !self.teams.iter().any(|x| x.id == old.id) {
                self.teams.insert(0, old);
            }
        }
    }

    /// No favourite any more (the team stays followed).
    pub fn clear_favourite(&mut self) {
        if let Some(old) = self.favourite.take() {
            self.teams.insert(0, old);
        }
    }

    /// Follow a team, or stop following it (the favourite too).
    pub fn toggle_team(&mut self, t: TeamRef) {
        if self.is_favourite(&t.id) {
            self.favourite = None;
        } else if self.teams.iter().any(|x| x.id == t.id) {
            self.teams.retain(|x| x.id != t.id);
        } else {
            self.teams.push(t);
        }
    }

    pub fn toggle_league(&mut self, l: LeagueRef) {
        if self.follows_league(&l.slug) {
            self.leagues.retain(|x| x.slug != l.slug);
        } else {
            self.leagues.push(l);
        }
    }
}

// ---------- matches and tables ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Pre,
    Live,
    Post,
    /// Postponed, cancelled, abandoned.
    Off,
}

impl State {
    fn rank(self) -> u8 {
        match self {
            State::Pre => 0,
            State::Live => 1,
            State::Post | State::Off => 2,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Side {
    pub id: String,
    pub name: String,
    pub short: String,
    pub abbr: String,
    pub score: Option<u32>,
    /// The score as the sport writes it, when it isn't one number: cricket's "179/4 (39 ov)",
    /// tennis's games in each set ("6 3 7").
    pub text: Option<String>,
    pub winner: bool,
}

/// A place in a field (golf, motor racing).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Place {
    pub pos: u32,
    pub id: String,
    pub name: String,
    pub short: String,
    /// Golf's score to par ("-14"); empty in racing.
    pub score: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Goal {
    pub minute: String,
    pub who: String,
    /// The team ESPN credits it to.
    pub team: String,
    pub own: bool,
    pub pen: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Match {
    pub id: String,
    pub league: String,
    pub league_name: String,
    /// Kick-off, Unix seconds (UTC).
    pub start: i64,
    pub state: State,
    /// "67'", "HT", "FT", "AET", "Postponed".
    pub detail: String,
    pub home: Side,
    pub away: Side,
    pub goals: Vec<Goal>,
    /// Red cards: (minute, who, team).
    pub reds: Vec<(String, String, String)>,
    /// The match page on ESPN.
    pub link: String,
    /// Where it's played.
    pub venue: String,
    /// More about it: the round ("Men's Singles · Final"), the weight class, the session
    /// ("Abu Dhabi GP · Race"), or how a cricket match stands ("India need 45 runs").
    pub note: String,
    /// A golf tournament's or a race's places, best first (no home and away then).
    pub field: Vec<Place>,
}

impl Match {
    pub fn has(&self, team: &str) -> bool {
        self.home.id == team || self.away.id == team || self.field.iter().any(|p| p.id == team)
    }

    /// A golf tournament or a race: a field rather than two sides.
    pub fn is_field(&self) -> bool {
        self.home.id.is_empty() && self.away.id.is_empty()
    }

    pub fn scores(&self) -> (u32, u32) {
        (self.home.score.unwrap_or(0), self.away.score.unwrap_or(0))
    }

    /// "Arsenal 2–1 Chelsea" (or "Arsenal vs Chelsea" before kick-off).
    pub fn line(&self) -> String {
        if self.is_field() {
            return match (self.state, self.field.first()) {
                (State::Post | State::Live, Some(p)) => format!("{} · {}", self.note, p.short),
                _ => self.note.clone(),
            };
        }
        match self.state {
            State::Pre | State::Off => format!("{} vs {}", self.home.short, self.away.short),
            _ => {
                let (h, a) = self.scores();
                format!("{} {h}–{a} {}", self.home.short, self.away.short)
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub rank: u32,
    /// Share of games won (0–1; AFL's "percentage" is points for over against, ×100).
    pub pct: Option<f32>,
    /// Games behind the leader (basketball, baseball, American football).
    pub gb: Option<f32>,
    /// Overtime losses (ice hockey), no results (cricket).
    pub otl: u32,
    /// What the place is worth as the sport writes it: golf's "-14".
    pub text: Option<String>,
    pub id: String,
    pub name: String,
    pub abbr: String,
    pub p: u32,
    pub w: u32,
    pub d: u32,
    pub l: u32,
    pub gd: i32,
    pub pts: i32,
    /// What finishing here means (Champions League, relegation…) and its colour.
    pub note: Option<([f32; 3], String)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub name: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    pub league: String,
    pub name: String,
    pub groups: Vec<Group>,
}

/// Everything the Football tab shows.
#[derive(Clone, Default)]
pub struct Data {
    /// Sorted by kick-off.
    pub matches: Vec<Match>,
    pub tables: Vec<Table>,
    /// At least one round of fetching has finished.
    pub loaded: bool,
    pub error: Option<String>,
}

/// A moment worth a card.
#[derive(Clone, PartialEq, Debug)]
pub enum Moment {
    /// Your favourite team kicks off in this many minutes.
    Soon(i64),
    Kickoff,
    Goal(Option<Goal>),
    Red(String, String, String),
    HalfTime,
    FullTime,
}

#[derive(Clone, Debug)]
pub struct Update {
    pub what: Moment,
    pub m: Match,
    /// The side that scored (for goals): true = home.
    pub home_scored: Option<bool>,
}

/// A team found by the search.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub team: TeamRef,
    /// "England · Premier League", "National team".
    pub place: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct LeagueInfo {
    pub slug: String,
    pub name: String,
    pub country: String,
    /// ESPN's number for its logo (the version for dark backgrounds), "" when it has none.
    pub logo: String,
}

impl LeagueInfo {
    /// The key its logo is fetched and kept under (as crests are, by team).
    pub fn logo_key(&self) -> Option<String> {
        (!self.logo.is_empty()).then(|| format!("lg{}", self.logo))
    }
}

// ---------- time ----------

pub fn now_unix() -> i64 {
    crate::dex::now_unix()
}

/// Local time minus UTC, in seconds (rounded to the quarter hour).
pub fn utc_offset() -> i64 {
    let n = calendar::local_now();
    let local = n.date.days() * 86_400 + n.h as i64 * 3600 + n.min as i64 * 60 + n.s as i64;
    ((local - now_unix()) as f64 / 900.0).round() as i64 * 900
}

/// The local date and time of a Unix time.
pub fn local(t: i64) -> (Date, u32, u32) {
    let l = t + utc_offset();
    (Date::from_days(l.div_euclid(86_400)), (l.rem_euclid(86_400) / 3600) as u32, (l.rem_euclid(3600) / 60) as u32)
}

pub fn clock(t: i64) -> String {
    let (_, h, m) = local(t);
    if calendar::uses_24h() {
        format!("{h:02}:{m:02}")
    } else {
        format!("{}:{m:02} {}", match h % 12 { 0 => 12, h => h }, if h < 12 { "AM" } else { "PM" })
    }
}

/// "Today · Mon 14 Dec", "Tomorrow · Tue 15 Dec" or "Sat 20 Dec".
/// "25 Jan 2026".
pub fn date_year(t: i64) -> String {
    let (d, _, _) = local(t);
    let s = d.short();
    format!("{} {}", s.split_once(' ').map(|x| x.1).unwrap_or(&s), d.y)
}

pub fn day_long(t: i64) -> String {
    let (d, _, _) = local(t);
    match day(t).as_str() {
        w @ ("Today" | "Tomorrow" | "Yesterday") => format!("{w} · {}", d.short()),
        _ => d.short(),
    }
}

/// "December 2026".
pub fn month_year(t: i64) -> String {
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (d, _, _) = local(t);
    format!("{} {}", NAMES[(d.m as usize).clamp(1, 12) - 1], d.y)
}

/// "Today", or "Sat 20 Dec".
pub fn date_or_today(t: i64) -> String {
    let (d, _, _) = local(t);
    if d.days() == calendar::local_now().date.days() { "Today".into() } else { d.short() }
}

/// "Today", "Tomorrow", "Yesterday" or "Sat 20 Dec".
pub fn day(t: i64) -> String {
    let (d, _, _) = local(t);
    let today = calendar::local_now().date;
    match d.days() - today.days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        _ => d.short(),
    }
}

/// "in 3 h 20 min", "in 5 days".
pub fn until(t: i64) -> String {
    let s = (t - now_unix()).max(0);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("in {} min", s / 60),
        3600..=86_399 => match (s / 60) % 60 {
            0 => format!("in {} h", s / 3600),
            m => format!("in {} h {m} min", s / 3600),
        },
        _ => {
            let (d, _, _) = local(t);
            match d.days() - calendar::local_now().date.days() {
                1 => "tomorrow".into(),
                n => format!("in {n} days"),
            }
        }
    }
}

pub(crate) fn parse_time(s: &str) -> Option<i64> {
    let d = Date::parse(s.get(..10)?)?;
    let h: i64 = s.get(11..13)?.parse().ok()?;
    let m: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = if s.as_bytes().get(16) == Some(&b':') { s.get(17..19).and_then(|x| x.parse().ok()).unwrap_or(0) } else { 0 };
    Some(d.days() * 86_400 + h * 3600 + m * 60 + sec)
}

/// "20261220", the day ESPN's scoreboard is asked for.
fn ymd(t: i64) -> String {
    let d = Date::from_days(t.div_euclid(86_400));
    format!("{:04}{:02}{:02}", d.y, d.m, d.d)
}

// ---------- leagues by country ----------

/// The country (or "International") of a league, from the start of its slug.
pub fn country(slug: &str) -> &'static str {
    let code = slug.split('.').next().unwrap_or("");
    match code {
        "eng" => "England",
        "sco" => "Scotland",
        "wal" => "Wales",
        "nir" => "Northern Ireland",
        "irl" => "Ireland",
        "esp" => "Spain",
        "ger" => "Germany",
        "ita" => "Italy",
        "fra" => "France",
        "ned" => "Netherlands",
        "por" => "Portugal",
        "bel" => "Belgium",
        "tur" => "Türkiye",
        "gre" => "Greece",
        "aut" => "Austria",
        "sui" => "Switzerland",
        "den" => "Denmark",
        "nor" => "Norway",
        "swe" => "Sweden",
        "fin" => "Finland",
        "rus" => "Russia",
        "ukr" => "Ukraine",
        "pol" => "Poland",
        "cze" => "Czechia",
        "rou" => "Romania",
        "cro" => "Croatia",
        "srb" => "Serbia",
        "isr" => "Israel",
        "cyp" => "Cyprus",
        "usa" => "USA",
        "mex" => "Mexico",
        "can" => "Canada",
        "crc" => "Costa Rica",
        "hon" => "Honduras",
        "gua" => "Guatemala",
        "slv" => "El Salvador",
        "jam" => "Jamaica",
        "bra" => "Brazil",
        "arg" => "Argentina",
        "chi" => "Chile",
        "col" => "Colombia",
        "uru" => "Uruguay",
        "par" => "Paraguay",
        "per" => "Peru",
        "ecu" => "Ecuador",
        "bol" => "Bolivia",
        "ven" => "Venezuela",
        "aus" => "Australia",
        "nzl" => "New Zealand",
        "jpn" => "Japan",
        "kor" => "South Korea",
        "chn" => "China",
        "ind" => "India",
        "idn" => "Indonesia",
        "mys" => "Malaysia",
        "sgp" => "Singapore",
        "tha" => "Thailand",
        "vie" => "Vietnam",
        "ksa" => "Saudi Arabia",
        "uae" => "UAE",
        "qat" => "Qatar",
        "rsa" => "South Africa",
        "egy" => "Egypt",
        "nga" => "Nigeria",
        "gha" => "Ghana",
        "ken" => "Kenya",
        "mar" => "Morocco",
        _ => "International",
    }
}

/// What kind of competition a league is: "Top flight", "Tier 2", "Cup", "Women's & youth".
pub fn tier_label(l: &LeagueInfo) -> String {
    if l.slug.contains('/') {
        return l.country.clone();
    }
    let (rank, _) = league_rank(l);
    match rank {
        0 | 1 => "Top flight".into(),
        2..=9 => format!("Tier {rank}"),
        10 => "Cup & competitions".into(),
        _ => "Women's & youth".into(),
    }
}

/// Where a league belongs in the list of all leagues: its country, or for a competition
/// between countries or between clubs of several countries, its continent.
pub fn group(slug: &str) -> &'static str {
    if let Some((_, league)) = slug.split_once('/') {
        return other_group(league);
    }
    match slug.split('.').next().unwrap_or("") {
        "fifa" => "World (FIFA)",
        "uefa" => "Europe (UEFA)",
        "conmebol" => "South America (CONMEBOL)",
        "concacaf" | "campeones" => "North & Central America (CONCACAF)",
        "afc" | "aff" => "Asia (AFC)",
        "caf" => "Africa (CAF)",
        "ofc" => "Oceania (OFC)",
        _ => match country(slug) {
            "International" => "Other competitions",
            c => c,
        },
    }
}

/// This season's series named after a cricket team: "Australia" finds "England in Australia
/// ODI Series 2026/27", not the women's, A or under-19 sides unless the team is one.
fn cricket_series<'a>(team: &str, catalog: &'a [LeagueInfo], now: i64) -> Vec<&'a LeagueInfo> {
    let y: i32 = ymd(now)[..4].parse().unwrap_or(2026);
    let seasons = [format!("{}/{:02}", y - 1, y % 100), format!("{y}/{:02}", (y + 1) % 100), format!("{y}"), format!("{}", y + 1)];
    let t = team.to_lowercase();
    let side = |n: &str| ["women", "under-19", " a ", "u19"].into_iter().filter(|k| n.contains(k)).collect::<Vec<_>>();
    let mut v: Vec<&LeagueInfo> = catalog
        .iter()
        .filter(|l| sport_of(&l.slug) == "cricket")
        .filter(|l| {
            let n = format!(" {} ", l.name.to_lowercase());
            let named = n.contains(&format!(" {t} "));
            named && side(&n) == side(&format!(" {t} ")) && seasons.iter().any(|s| n.contains(s.as_str()))
        })
        .collect();
    v.truncate(6);
    v
}

/// Cricket's competitions by kind: its numbers say nothing, its names do.
fn cricket_group(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("women") {
        "Women's"
    } else if n.contains("under-19") || n.contains("u19") || n.contains(" a ") || n.ends_with(" a") {
        "Youth & A teams"
    } else if n.contains(" tour of ") || n.contains(" in ") || n.contains("icc") || n.contains("world cup") || n.contains("ashes") || n.contains("trophy 20") || n.contains(" test") || n.contains("odi") || n.contains("t20i") {
        "International"
    } else {
        "Leagues & domestic"
    }
}

/// Outside football, leagues fall into a few kinds rather than countries.
fn other_group(league: &str) -> &'static str {
    let l = league.to_lowercase();
    if l.contains("college") || l.starts_with("ncaa") {
        "College"
    } else if l.contains("summer") {
        "Summer leagues"
    } else if l.contains("winter-league") || l.contains("caribbean") || l.starts_with("ll") {
        "Winter & youth leagues"
    } else if l.contains("olympic") || l.contains("fiba") || l.contains("world") || l.contains("wbbc") {
        "International"
    } else if l.contains("women") || l == "wnba" || l == "pwhl" {
        "Women's"
    } else {
        "Professional"
    }
}

/// The order of the groups: the continents' competitions first, then countries A to Z, then
/// the rest (outside football: professional leagues first).
pub fn group_order(g: &str) -> (u8, String) {
    const KINDS: [&str; 10] = ["Professional", "Franchise leagues", "Leagues & domestic", "International", "Women's", "College", "Youth & A teams", "Summer leagues", "Winter & youth leagues", "Other"];
    if let Some(i) = KINDS.iter().position(|k| *k == g) {
        return (i as u8, String::new());
    }
    const CONTINENTS: [&str; 7] = ["World (FIFA)", "Europe (UEFA)", "South America (CONMEBOL)", "North & Central America (CONCACAF)", "Asia (AFC)", "Africa (CAF)", "Oceania (OFC)"];
    match CONTINENTS.iter().position(|c| *c == g) {
        Some(i) => (i as u8, String::new()),
        None if g == "Other competitions" => (u8::MAX, String::new()),
        None => (100, g.to_string()),
    }
}

/// Within a group: the top flight, then the tiers below, then cups; women's and youth last.
pub fn league_rank(l: &LeagueInfo) -> (u8, String) {
    let name = l.name.to_lowercase();
    if let Some((_, league)) = l.slug.split_once('/') {
        // The big leagues first: NBA, NFL, MLB, NHL, AFL, NRL…
        const MAJOR: [&str; 16] = ["nba", "nfl", "mlb", "nhl", "afl", "3", "wnba", "nbl", "242041", "180659", "atp", "wta", "pga", "f1", "ufc", "lpga"];
        // Cricket's big competitions in the order they're listed, before the one-off series.
        if let Some(i) = CRICKET.iter().position(|(id, _, _)| *id == league) {
            return (0, format!("{i:03}"));
        }
        return (if MAJOR.contains(&league) { 0 } else { 5 }, name);
    }
    let tier = match l.slug.rsplit('.').next().and_then(|t| t.parse::<u8>().ok()) {
        Some(n) => n.min(9),
        None => 10,
    };
    let other = l.slug.contains(".w.") || name.contains("women") || name.contains("u-") || name.contains("u2") || name.contains("u1");
    (tier + if other { 20 } else { 0 }, name)
}

/// Every league, in the order the list shows them, each with its group.
pub fn all_leagues(all: &[LeagueInfo]) -> Vec<LeagueInfo> {
    let mut v = all.to_vec();
    // A sport at a time (football first), then by group and rank within it.
    v.sort_by_cached_key(|l| (SPORTS.iter().position(|s| s.key == sport_of(&l.slug)).unwrap_or(99), group_order(&l.country), league_rank(l)));
    v
}

/// Leagues and cups for national teams (their teams are countries).
fn international(slug: &str) -> bool {
    matches!(slug.split('.').next().unwrap_or(""), "fifa" | "uefa" | "afc" | "caf" | "concacaf" | "conmebol" | "ofc")
        && !slug.contains("champions")
        && !slug.contains("europa")
        && !slug.contains("conference")
        && !slug.contains("libertadores")
        && !slug.contains("sudamericana")
        && !slug.contains("cwc")
}

/// The leagues offered before ESPN's full list has come in.
fn known_leagues() -> Vec<LeagueInfo> {
    [
        ("eng.1", "Premier League", "23"),
        ("eng.2", "Championship", "24"),
        ("esp.1", "LALIGA", "15"),
        ("ger.1", "Bundesliga", "10"),
        ("ita.1", "Serie A", "12"),
        ("fra.1", "Ligue 1", "9"),
        ("ned.1", "Eredivisie", "11"),
        ("por.1", "Liga Portugal", "14"),
        ("sco.1", "Scottish Premiership", "45"),
        ("usa.1", "MLS", "19"),
        ("aus.1", "A-League Men", "1308"),
        ("ind.1", "Indian Super League", "2334"),
        ("ksa.1", "Saudi Pro League", "2488"),
        ("uefa.champions", "UEFA Champions League", "2"),
        ("uefa.europa", "UEFA Europa League", "2310"),
        ("fifa.world", "FIFA World Cup", "4"),
    ]
    .into_iter()
    .map(|(slug, name, logo)| LeagueInfo { slug: slug.into(), name: name.into(), country: group(slug).into(), logo: logo.into() })
    .chain(
        [
            ("australian-football/afl", "AFL", "/i/teamlogos/leagues/500/afl.png"),
            ("rugby-league/3", "NRL", "/i/teamlogos/leagues/500/nrl.png"),
            ("rugby/242041", "Super Rugby Pacific", ""),
            ("rugby/180659", "Six Nations", ""),
            ("basketball/nba", "NBA", "/i/teamlogos/leagues/500-dark/nba.png"),
            ("basketball/nbl", "NBL", ""),
            ("basketball/wnba", "WNBA", "/i/teamlogos/leagues/500-dark/wnba.png"),
            ("football/nfl", "NFL", "/i/teamlogos/leagues/500/nfl.png"),
            ("baseball/mlb", "MLB", "/i/teamlogos/leagues/500/mlb.png"),
            ("hockey/nhl", "NHL", "/i/teamlogos/leagues/500/nhl.png"),
            ("tennis/atp", "ATP", ""),
            ("tennis/wta", "WTA", ""),
            ("golf/pga", "PGA Tour", ""),
            ("golf/lpga", "LPGA", ""),
            ("racing/f1", "F1", ""),
            ("mma/ufc", "UFC", ""),
        ]
        .into_iter()
        .map(|(slug, name, logo)| LeagueInfo { slug: slug.into(), name: name.into(), country: group(slug).into(), logo: logo.into() })
        .chain(CRICKET.iter().map(|(id, name, kind)| LeagueInfo { slug: format!("cricket/{id}"), name: name.to_string(), country: kind.to_string(), logo: String::new() })),
    )
    .collect()
}

fn leagues_cache(sport: &str) -> PathBuf {
    if sport == "soccer" {
        util::config_dir().join("football-leagues.json")
    } else {
        util::config_dir().join(format!("sports-leagues-{sport}.json"))
    }
}

/// Every league and cup ESPN covers, every sport (about 220 in football alone), from the
/// copies saved last time (or the well-known ones until then).
pub fn leagues() -> Vec<LeagueInfo> {
    let known = known_leagues();
    let mut out: Vec<LeagueInfo> = Vec::new();
    for sp in SPORTS {
        let v: Option<Value> = std::fs::read_to_string(leagues_cache(sp.key)).ok().and_then(|s| serde_json::from_str(&s).ok());
        match v.as_ref().map(|v| parse_leagues(v, sp.key)) {
            Some(l) if !l.is_empty() => out.extend(l),
            _ => out.extend(known.iter().filter(|l| sport_of(&l.slug) == sp.key).cloned()),
        }
    }
    // ESPN's cricket list is only the latest 500 series: the big competitions always, and
    // what searches have turned up since.
    for l in cricket_known().into_iter().chain(found_leagues()) {
        match out.iter_mut().find(|x| x.slug == l.slug) {
            // Ours is grouped better ("Franchise leagues").
            Some(x) => x.country = l.country,
            None => out.push(l),
        }
    }
    out
}

/// Cricket's big competitions: (ESPN's number, name, kind).
const CRICKET: [(&str, &str, &str); 31] = [
    ("8048", "Indian Premier League", "Franchise leagues"),
    ("8044", "Big Bash League", "Franchise leagues"),
    ("19601", "The Hundred", "Franchise leagues"),
    ("21275", "SA20", "Franchise leagues"),
    ("8679", "Pakistan Super League", "Franchise leagues"),
    ("8623", "Caribbean Premier League", "Franchise leagues"),
    ("21266", "Major League Cricket", "Franchise leagues"),
    ("20921", "International League T20", "Franchise leagues"),
    ("8653", "Bangladesh Premier League", "Franchise leagues"),
    ("18522", "Abu Dhabi T10", "Franchise leagues"),
    ("19430", "ICC World Test Championship", "International"),
    ("8039", "ICC Men's Cricket World Cup", "International"),
    ("8604", "ICC Men's T20 World Cup", "International"),
    ("8037", "ICC Champions Trophy", "International"),
    ("20957", "Men's T20 Asia Cup", "International"),
    ("21282", "Women's Premier League", "Women's"),
    ("21284", "Women's Big Bash League", "Women's"),
    ("21376", "The Hundred (Women)", "Women's"),
    ("8634", "ICC Women's T20 World Cup", "Women's"),
    ("20898", "Women's Caribbean Premier League", "Women's"),
    ("8897", "Women's National Cricket League", "Women's"),
    ("8043", "Sheffield Shield", "Leagues & domestic"),
    ("8626", "One-Day Cup (Australia)", "Leagues & domestic"),
    ("8050", "Ranji Trophy", "Leagues & domestic"),
    ("8661", "Syed Mushtaq Ali Trophy", "Leagues & domestic"),
    ("8890", "Vijay Hazare Trophy", "Leagues & domestic"),
    ("8630", "Duleep Trophy", "Leagues & domestic"),
    ("8828", "Plunket Shield", "Leagues & domestic"),
    ("8335", "One-Day Cup (England)", "Leagues & domestic"),
    ("8660", "National T20 Cup (Pakistan)", "Leagues & domestic"),
    ("8840", "Quaid-e-Azam Trophy", "Leagues & domestic"),
];

fn cricket_known() -> Vec<LeagueInfo> {
    known_leagues().into_iter().filter(|l| sport_of(&l.slug) == "cricket").collect()
}

/// Competitions searches found that the catalogs leave out, kept between runs.
fn found_path() -> PathBuf {
    util::config_dir().join("sports-leagues-found.json")
}

fn found_leagues() -> Vec<LeagueInfo> {
    let v: Option<Value> = std::fs::read_to_string(found_path()).ok().and_then(|s| serde_json::from_str(&s).ok());
    v.as_ref()
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|l| Some(LeagueInfo { slug: l["slug"].as_str()?.to_string(), name: l["name"].as_str()?.to_string(), country: l["country"].as_str().unwrap_or("").to_string(), logo: String::new() }))
        .collect()
}

fn save_found(add: &[LeagueInfo]) {
    let mut all = found_leagues();
    for l in add {
        if !all.iter().any(|x| x.slug == l.slug) {
            all.push(l.clone());
        }
    }
    let v: Vec<Value> = all.iter().map(|l| serde_json::json!({ "slug": l.slug, "name": l.name, "country": l.country })).collect();
    let _ = std::fs::write(found_path(), serde_json::to_string(&v).unwrap_or_default());
}

/// ESPN's search for a sport's competitions by name ("indian premier" finds the IPL).
fn search_leagues_online(q: &str, sport: &str) -> Vec<LeagueInfo> {
    let path = format!("/apis/common/v3/search?query={}&type=league&sport={sport}&limit=12", encode(q.trim()));
    let Ok(v) = get_from("site.web.api.espn.com", &path) else { return Vec::new() };
    let mut out: Vec<LeagueInfo> = Vec::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let id = str_of(&i["id"]);
        let name = i["displayName"].as_str().unwrap_or("").trim().to_string();
        if id.is_empty() || name.is_empty() || out.iter().any(|l| l.slug.ends_with(&format!("/{id}"))) {
            continue;
        }
        // Warm-up matches aren't a competition to follow.
        if name.to_lowercase().contains("warm-up") {
            continue;
        }
        let country = if sport == "cricket" { cricket_group(&name).to_string() } else { "Other".to_string() };
        out.push(LeagueInfo { slug: format!("{sport}/{id}"), name, country, logo: String::new() });
    }
    out
}

fn parse_leagues(v: &Value, sport: &str) -> Vec<LeagueInfo> {
    let mut out = Vec::new();
    for l in v["leagues"].as_array().into_iter().flatten() {
        let (Some(slug), Some(name)) = (l["slug"].as_str(), l["name"].as_str()) else { continue };
        // Not a competition with fixtures of its own.
        if slug.is_empty() || slug.ends_with(".friendly") || slug == "all" {
            continue;
        }
        let hrefs: Vec<&str> = l["logos"].as_array().into_iter().flatten().filter_map(|x| x["href"].as_str()).collect();
        if sport == "soccer" {
            let name = l["abbreviation"].as_str().filter(|a| a.len() > 3 && a.len() < name.len()).unwrap_or(name);
            // The logo for dark backgrounds: ".../500-dark/23.png" gives "23".
            let logo = hrefs.iter().find(|h| h.contains("-dark/")).and_then(|h| h.rsplit('/').next()).and_then(|f| f.strip_suffix(".png")).unwrap_or("").to_string();
            out.push(LeagueInfo { slug: slug.into(), name: name.into(), country: group(slug).into(), logo });
        } else {
            // Short names read better here: "NBA", "NRL", "NHL" (but "Six Nations", not "6N").
            let abbr = l["abbreviation"].as_str().unwrap_or("");
            let name = if !abbr.is_empty() && abbr.len() <= 5 && abbr.chars().all(|c| c.is_ascii_uppercase()) && !matches!(abbr, "OLYBB" | "OLYWRS" | "PUERT" | "DOMWL" | "VENWL" | "CBWS" | "WBBC" | "CSOFT" | "CBASE" | "CWHOC") { abbr } else { name };
            let logo = hrefs.iter().find(|h| h.contains("-dark/")).or(hrefs.first()).and_then(|h| image_path(h)).unwrap_or_default();
            let slug = format!("{sport}/{slug}");
            let country = if sport == "cricket" { cricket_group(name).to_string() } else { group(&slug).to_string() };
            out.push(LeagueInfo { country, slug, name: name.into(), logo });
        }
    }
    out
}

/// Leagues whose name, slug or country matches what was typed.
pub fn find_leagues(all: &[LeagueInfo], q: &str) -> Vec<LeagueInfo> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u8, &LeagueInfo)> = all
        .iter()
        .filter_map(|l| {
            let name = l.name.to_lowercase();
            let country = l.country.to_lowercase();
            // "ipl" is the Indian Premier League, "wbbl" the Women's Big Bash League.
            let initials: String = name.split(|c: char| c.is_whitespace() || c == '-').filter_map(|w| w.chars().next()).filter(|c| c.is_alphanumeric()).collect();
            let score = if name.starts_with(&q) || country.starts_with(&q) || (q.len() >= 2 && initials == q) {
                0
            } else if name.contains(&q) || country.contains(&q) || l.slug.starts_with(&q) {
                1
            } else {
                return None;
            };
            // A country's top flight before its second tier, women's and youth leagues.
            let tier = if l.slug.ends_with(".1") { 0 } else { 1 } + if l.slug.contains(".w.") || name.contains("women") { 2 } else { 0 };
            Some((score * 4 + tier, l))
        })
        .collect();
    hits.sort_by_key(|(s, _)| *s);
    hits.into_iter().map(|(_, l)| l.clone()).collect()
}

// ---------- fetching ----------

pub(crate) fn get_from(host: &str, path: &str) -> Result<Value, String> {
    // A golf leaderboard runs past a megabyte (every player's every round), and so does a
    // month of a big league's games.
    let cap = if path.contains("limit=1000") { 16 << 20 } else if path.contains("/golf/") { 6 << 20 } else { 1 << 20 };
    let (status, body) = crate::usage::https_get_capped(host, path, String::from("Accept: application/json\r\n"), cap)?;
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    serde_json::from_slice(&body).map_err(|_| "unreadable response".to_string())
}

fn get(path: &str) -> Result<Value, String> {
    get_from(HOST, path)
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            b' ' => "%20".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn str_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn score_of(c: &Value) -> Option<u32> {
    match &c["score"] {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64().map(|x| x as u32),
        Value::Object(o) => o
            .get("displayValue")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .or_else(|| o.get("value").and_then(|v| v.as_f64()).map(|f| f as u32)),
        _ => None,
    }
}

fn side_of(c: &Value) -> Side {
    let t = &c["team"];
    let name = t["displayName"].as_str().unwrap_or("").to_string();
    // Cricket writes runs, wickets and overs: "179/4 (39 ov)". Its number is the runs.
    let raw = c["score"].as_str().unwrap_or("").trim();
    let text = (!raw.is_empty() && raw.parse::<u32>().is_err()).then(|| raw.to_string());
    let score = score_of(c).or_else(|| text.as_ref().and_then(|t| t.split(|ch: char| !ch.is_ascii_digit()).next()).and_then(|n| n.parse().ok()));
    Side {
        id: str_of(&t["id"]),
        short: t["shortDisplayName"].as_str().filter(|s| !s.is_empty() && Some(*s) != t["abbreviation"].as_str()).map(String::from).unwrap_or_else(|| name.clone()),
        abbr: t["abbreviation"].as_str().unwrap_or("").to_string(),
        name,
        score,
        text,
        winner: c["winner"].as_bool().unwrap_or(false),
    }
}

/// Whether it's on, and how it stands ("67'", "Final", "Postponed").
fn state_of(status: &Value) -> (State, String) {
    let ty = &status["type"];
    let name = ty["name"].as_str().unwrap_or("");
    let state = match ty["state"].as_str().unwrap_or("pre") {
        _ if name.contains("POSTPONED") || name.contains("CANCELED") || name.contains("ABANDONED") || name.contains("SUSPENDED") => State::Off,
        "in" => State::Live,
        "post" => State::Post,
        _ => State::Pre,
    };
    let detail = match state {
        State::Pre => String::new(),
        State::Off => ty["description"].as_str().unwrap_or("Postponed").to_string(),
        _ => ty["shortDetail"].as_str().filter(|s| !s.is_empty()).or(status["displayClock"].as_str()).unwrap_or("").to_string(),
    };
    (state, detail)
}

fn link_of(x: &Value) -> String {
    let links: Vec<&str> = x["links"].as_array().into_iter().flatten().filter_map(|l| l["href"].as_str()).collect();
    links.iter().find(|h| h.contains("www.espn.com")).or(links.first()).map(|s| s.to_string()).unwrap_or_default()
}

/// Every match on a league's scoreboard, however its sport shapes them.
fn parse_board(v: &Value, slug: &str, lname: &str) -> Vec<Match> {
    let mut out = Vec::new();
    for e in v["events"].as_array().into_iter().flatten() {
        match kind(sport_of(slug)) {
            Kind::Team => out.extend(parse_event(e, Some((slug, lname)))),
            Kind::Duel => {
                let event = e["shortName"].as_str().or(e["name"].as_str()).unwrap_or(lname).to_string();
                // Tennis: the tournament's draws (singles only), each with its matches.
                for g in e["groupings"].as_array().into_iter().flatten() {
                    let draw = g["grouping"]["displayName"].as_str().unwrap_or("");
                    if draw.contains("Doubles") {
                        continue;
                    }
                    for c in g["competitions"].as_array().into_iter().flatten() {
                        let round = c["round"]["displayName"].as_str().unwrap_or("");
                        let note = [draw, round].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                        out.extend(parse_duel(e, c, slug, &event, note));
                    }
                }
                // MMA: the card's fights.
                for c in e["competitions"].as_array().into_iter().flatten() {
                    let class = c["type"]["abbreviation"].as_str().unwrap_or("").to_string();
                    out.extend(parse_duel(e, c, slug, &event, class));
                }
            }
            Kind::Field => out.extend(parse_field(e, slug, lname)),
        }
    }
    out
}

/// One player against another: a tennis match, a fight.
fn parse_duel(e: &Value, c: &Value, slug: &str, event: &str, note: String) -> Option<Match> {
    let id = str_of(&c["id"]);
    let start = parse_time(c["date"].as_str().or(c["startDate"].as_str()).or(e["date"].as_str())?)?;
    let (state, mut detail) = state_of(&c["status"]);
    let mut sides = Vec::new();
    for t in c["competitors"].as_array()? {
        let a = &t["athlete"];
        let raw = str_of(&t["id"]);
        if raw.is_empty() || !a.is_object() {
            return None;
        }
        let pid = team_key(slug, &raw);
        if let Some(h) = a["flag"]["href"].as_str() {
            note_logo(&pid, h);
        }
        let name = a["displayName"].as_str().unwrap_or("").to_string();
        // A tennis player's games in each set, and the sets won.
        let sets: Vec<&Value> = t["linescores"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
        let tennis = sport_of(slug) == "tennis" && !sets.is_empty() && state != State::Pre;
        let text = tennis.then(|| sets.iter().map(|l| l["value"].as_f64().unwrap_or(0.0).to_string()).collect::<Vec<_>>().join(" "));
        let score = tennis.then(|| sets.iter().filter(|l| l["winner"].as_bool() == Some(true)).count() as u32);
        let side = Side {
            id: pid,
            short: a["shortName"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| name.clone()),
            abbr: a["flag"]["alt"].as_str().unwrap_or("").chars().take(3).collect::<String>().to_uppercase(),
            name,
            score,
            text,
            winner: t["winner"].as_bool().unwrap_or(false),
        };
        let first = t["homeAway"].as_str().map(|h| h == "home").unwrap_or(t["order"].as_u64() == Some(1));
        sides.push((first, side));
    }
    if sides.len() != 2 {
        return None;
    }
    sides.sort_by_key(|(first, _)| !*first);
    let away = sides.pop()?.1;
    let home = sides.pop()?.1;
    // A fight's finish: the round and the time in it.
    if sport_of(slug) == "mma" && state == State::Post {
        let round = c["status"]["period"].as_u64().unwrap_or(0);
        let clock = c["status"]["displayClock"].as_str().unwrap_or("");
        if round > 0 {
            detail = format!("R{round} {clock}").trim().to_string();
        }
    }
    let venue = c["venue"]["fullName"].as_str().or(e["venue"]["fullName"].as_str()).or(e["venues"][0]["fullName"].as_str()).unwrap_or("").to_string();
    Some(Match { id, league: slug.to_string(), league_name: event.to_string(), start, state, detail, home, away, goals: Vec::new(), reds: Vec::new(), link: link_of(e), venue, note, field: Vec::new() })
}

/// A golf tournament or a race weekend: its field and their places. A weekend gives its
/// qualifying and race (and whichever session is on now).
fn parse_field(e: &Value, slug: &str, lname: &str) -> Vec<Match> {
    let event = e["shortName"].as_str().or(e["name"].as_str()).unwrap_or("").to_string();
    let comps: Vec<&Value> = e["competitions"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
    let golf = sport_of(slug) == "golf";
    let mut out = Vec::new();
    for c in &comps {
        let session = c["type"]["abbreviation"].as_str().unwrap_or("");
        let (state, detail) = state_of(&c["status"]);
        let wanted = golf || comps.len() == 1 || matches!(session, "Race" | "Qual" | "Sprint") || state == State::Live;
        if !wanted {
            continue;
        }
        let Some(start) = c["date"].as_str().or(e["date"].as_str()).and_then(parse_time) else { continue };
        let mut field: Vec<Place> = Vec::new();
        if state != State::Pre {
            for t in c["competitors"].as_array().into_iter().flatten() {
                let a = &t["athlete"];
                let raw = str_of(&t["id"]);
                if raw.is_empty() {
                    continue;
                }
                let id = team_key(slug, &raw);
                if let Some(h) = a["flag"]["href"].as_str() {
                    note_logo(&id, h);
                }
                let name = a["displayName"].as_str().unwrap_or("").to_string();
                let short = a["shortName"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| name.clone());
                let score = match &t["score"] {
                    Value::String(s) => s.clone(),
                    Value::Object(o) => o.get("displayValue").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    _ => String::new(),
                };
                field.push(Place { pos: t["order"].as_u64().unwrap_or(0) as u32, id, name, short, score });
            }
            field.sort_by_key(|p| if p.pos == 0 { u32::MAX } else { p.pos });
            field.truncate(40);
        }
        let session_name = match session {
            "Qual" => "Qualifying",
            "" => "",
            s => s,
        };
        let note = if golf || session_name.is_empty() { event.clone() } else { format!("{event} · {session_name}") };
        let id = if golf { str_of(&e["id"]) } else { format!("{}-{}", str_of(&e["id"]), str_of(&c["id"])) };
        let venue = e["circuit"]["fullName"].as_str().or(c["venue"]["fullName"].as_str()).unwrap_or("").to_string();
        out.push(Match { id, league: slug.to_string(), league_name: lname.to_string(), start, state, detail, home: Side::default(), away: Side::default(), goals: Vec::new(), reds: Vec::new(), link: link_of(e), venue, note, field });
    }
    out
}

/// Golf's tournaments still to come this season, from the scoreboard's calendar.
fn parse_calendar(v: &Value, slug: &str, lname: &str, now: i64) -> Vec<Match> {
    let mut out = Vec::new();
    for c in v["leagues"][0]["calendar"].as_array().into_iter().flatten() {
        let (Some(id), Some(label), Some(start)) = (c["id"].as_str(), c["label"].as_str(), c["startDate"].as_str().and_then(parse_time)) else { continue };
        if start > now && start <= now + KEEP_AHEAD {
            out.push(Match {
                id: id.to_string(),
                league: slug.to_string(),
                league_name: lname.to_string(),
                start,
                state: State::Pre,
                detail: String::new(),
                home: Side::default(),
                away: Side::default(),
                goals: Vec::new(),
                reds: Vec::new(),
                link: String::new(),
                venue: String::new(),
                note: label.to_string(),
                field: Vec::new(),
            });
        }
    }
    out
}

/// One match from a scoreboard or a team's schedule. `league` is the scoreboard's own league
/// (a schedule names each match's).
fn parse_event(x: &Value, league: Option<(&str, &str)>) -> Option<Match> {
    let id = str_of(&x["id"]);
    let start = parse_time(x["date"].as_str()?)?;
    let c = &x["competitions"][0];
    let status = if c["status"].is_object() { &c["status"] } else { &x["status"] };
    let (state, mut detail) = state_of(status);
    // Cricket says how it stands in words ("India need 45 runs"); its short detail is vague.
    let note = status["summary"].as_str().unwrap_or("").to_string();
    if !note.is_empty() && detail.is_empty() && state == State::Live {
        detail = "Live".into();
    }
    let mut home = Side::default();
    let mut away = Side::default();
    let mut art: Vec<(String, String)> = Vec::new();
    for t in c["competitors"].as_array()? {
        let mut s = side_of(t);
        if let Some(h) = t["team"]["logo"].as_str().or(t["team"]["logos"][0]["href"].as_str()) {
            art.push((s.id.clone(), h.to_string()));
        }
        if state == State::Pre || state == State::Off {
            s.score = None;
        }
        if t["homeAway"].as_str() == Some("away") {
            away = s;
        } else {
            home = s;
        }
    }
    if home.id.is_empty() || away.id.is_empty() {
        return None;
    }
    let (slug, lname) = match league {
        Some((s, n)) => (s.to_string(), n.to_string()),
        None => {
            let l = &x["league"];
            (
                l["slug"].as_str().unwrap_or("").to_string(),
                l["abbreviation"].as_str().or(l["shortName"].as_str()).or(l["name"].as_str()).unwrap_or("").to_string(),
            )
        }
    };
    // Outside football a team's number means something only within its league.
    if slug.contains('/') {
        home.id = team_key(&slug, &home.id);
        away.id = team_key(&slug, &away.id);
    }
    for (raw, h) in &art {
        note_logo(&team_key(&slug, raw), h);
    }
    let mut goals = Vec::new();
    let mut reds = Vec::new();
    for d in c["details"].as_array().into_iter().flatten() {
        if d["shootout"].as_bool() == Some(true) {
            continue;
        }
        let text = d["type"]["text"].as_str().unwrap_or("");
        let minute = d["clock"]["displayValue"].as_str().unwrap_or("").to_string();
        let a = &d["athletesInvolved"][0];
        let who = a["displayName"].as_str().or(a["shortName"].as_str()).unwrap_or("").to_string();
        let team = team_key(&slug, &str_of(&d["team"]["id"]));
        if d["scoringPlay"].as_bool() == Some(true) {
            goals.push(Goal {
                minute,
                who,
                team,
                own: d["ownGoal"].as_bool().unwrap_or(false) || text.contains("Own Goal"),
                pen: d["penaltyKick"].as_bool().unwrap_or(false) || text.starts_with("Penalty"),
            });
        } else if d["redCard"].as_bool().unwrap_or(false) || text.contains("Red Card") {
            reds.push((minute, who, team));
        }
    }
    let link = link_of(x);
    let venue = c["venue"]["fullName"].as_str().unwrap_or("").to_string();
    Some(Match { id, league: slug, league_name: lname, start, state, detail, home, away, goals, reds, link, venue, note, field: Vec::new() })
}

fn parse_table(v: &Value, slug: &str, fallback: &str) -> Option<Table> {
    // The parts that hold rows: the table itself, its groups, or (American sports) their
    // conferences or divisions.
    fn leaves<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        if v["standings"]["entries"].as_array().is_some_and(|e| !e.is_empty()) {
            out.push(v);
        } else {
            for k in v["children"].as_array().into_iter().flatten() {
                leaves(k, out);
            }
        }
    }
    let mut kids = Vec::new();
    leaves(v, &mut kids);
    let mut groups = Vec::new();
    for k in kids {
        let mut rows = Vec::new();
        for e in k["standings"]["entries"].as_array().into_iter().flatten() {
            let find = |n: &str| -> Option<f64> {
                e["stats"]
                    .as_array()
                    .and_then(|a| a.iter().find(|s| s["name"].as_str() == Some(n)))
                    .and_then(|s| s["value"].as_f64().or_else(|| s["displayValue"].as_str().and_then(|d| d.trim_start_matches('+').parse().ok())))
            };
            let stat = |names: &[&str]| -> f64 { names.iter().find_map(|n| find(n)).unwrap_or(0.0) };
            // A team, or (motor racing) a driver.
            let t = if e["team"].is_object() { &e["team"] } else { &e["athlete"] };
            let note = e["note"]["color"].as_str().and_then(hex).map(|c| zone(e["note"]["description"].as_str().unwrap_or(""), c));
            let id = team_key(slug, &str_of(&t["id"]));
            if let Some(h) = t["logos"][0]["href"].as_str().or(t["flag"]["href"].as_str()) {
                note_logo(&id, h);
            }
            let (w, l, d) = (stat(&["wins", "gamesWon", "matchesWon"]) as u32, stat(&["losses", "gamesLost", "matchesLost"]) as u32, stat(&["ties", "gamesDrawn", "matchesTied"]) as u32);
            let otl = stat(&["otLosses", "overtimeLosses", "OTLosses", "noresult"]) as u32;
            let p = match stat(&["gamesPlayed", "matchesPlayed"]) as u32 {
                0 => w + l + d + if sport_of(slug) == "hockey" { otl } else { 0 },
                n => n,
            };
            rows.push(Row {
                rank: stat(&["rank", "playoffSeed"]) as u32,
                id,
                // (Cricket's "short" name is its abbreviation: the full one reads better.)
                name: t["shortDisplayName"].as_str().filter(|s| Some(*s) != t["abbreviation"].as_str()).or(t["displayName"].as_str()).or(t["shortName"].as_str()).unwrap_or("").to_string(),
                abbr: t["abbreviation"].as_str().unwrap_or("").to_string(),
                p,
                w,
                d,
                l,
                gd: stat(&["pointDifferential", "pointsDifference", "differential"]) as i32,
                pts: stat(&["points", "championshipPts", "matchPoints"]) as i32,
                pct: find("winPercent").or_else(|| find("percentage")).or_else(|| find("netrr")).map(|x| x as f32),
                gb: find("gamesBehind").map(|x| x as f32),
                otl,
                text: None,
                note,
            });
        }
        // No places given: the best record first.
        if rows.iter().all(|r| r.rank == 0) {
            rows.sort_by(|a, b| b.pct.unwrap_or(0.0).total_cmp(&a.pct.unwrap_or(0.0)).then(b.w.cmp(&a.w)).then(b.pts.cmp(&a.pts)));
        }
        rows.sort_by_key(|r| if r.rank == 0 { u32::MAX } else { r.rank });
        for (i, r) in rows.iter_mut().enumerate() {
            if r.rank == 0 {
                r.rank = i as u32 + 1;
            }
        }
        likely_conference(&mut rows);
        if !rows.is_empty() {
            groups.push(Group { name: k["name"].as_str().unwrap_or("").to_string(), rows });
        }
    }
    let name = v["name"].as_str().filter(|_| groups.len() > 1).unwrap_or(fallback).to_string();
    (!groups.is_empty()).then(|| Table { league: slug.to_string(), name, groups })
}

/// Where a league's matches are: football and the team sports a day at a time over the week;
/// cricket's series a year at a time; MMA's cards, racing's weekends and tennis's tournaments
/// over the weeks kept; golf's tournament as it is now (its season is tens of megabytes).
fn board_paths(slug: &str, now: i64) -> Vec<String> {
    let base = format!("/apis/site/v2/sports/{}/scoreboard", api_path(slug));
    let sport = sport_of(slug);
    let mut years: Vec<String> = vec![ymd(now - 8 * 86_400)[..4].to_string(), ymd(now + KEEP_AHEAD)[..4].to_string()];
    years.dedup();
    // From a month back (ESPN dates a race weekend by its Friday, a tournament by its first
    // day) to six weeks on, in one call.
    let range = format!("{base}?dates={}-{}", ymd(now - 30 * 86_400), ymd(now + KEEP_AHEAD));
    match sport {
        "cricket" => years.iter().map(|y| format!("{base}?dates={y}&limit=300")).collect(),
        "golf" => vec![base],
        "tennis" => vec![base, range],
        "racing" | "mma" => vec![range],
        // ESPN refuses a range of days here, but takes a month: the months of two days back
        // to six days on.
        _ => {
            let mut months: Vec<String> = [-2, 0, 6].iter().map(|d| ymd(now + d * 86_400)[..6].to_string()).collect();
            months.dedup();
            months.iter().map(|m| format!("{base}?dates={m}&limit=1000")).collect()
        }
    }
}

/// A league's whole season, a month at a time ("202612"): from its first month to its last.
fn season_months(start: i64, end: i64) -> Vec<String> {
    let (mut y, mut m): (i64, i64) = (ymd(start)[..4].parse().unwrap_or(0), ymd(start)[4..6].parse().unwrap_or(1));
    let last = ymd(end)[..6].to_string();
    let mut out = Vec::new();
    while out.len() < 24 {
        let k = format!("{y:04}{m:02}");
        let done = k == last;
        out.push(k);
        if done {
            break;
        }
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    out
}

/// When a scoreboard's season starts and ends.
fn season_of(v: &Value) -> Option<(i64, i64)> {
    let s = &v["leagues"][0]["season"];
    let a = parse_time(s["startDate"].as_str()?)?;
    let b = parse_time(s["endDate"].as_str()?)?;
    (b > a && b - a < 400 * 86_400).then_some((a, b))
}

/// A golf tournament's leaderboard, as a table.
fn leaderboard(m: &Match) -> Table {
    let rows = m
        .field
        .iter()
        .map(|p| Row { rank: p.pos, id: p.id.clone(), name: p.name.clone(), abbr: String::new(), p: 0, w: 0, d: 0, l: 0, gd: 0, pts: 0, pct: None, gb: None, otl: 0, text: Some(p.score.clone()), note: None })
        .collect();
    Table { league: m.league.clone(), name: m.note.clone(), groups: vec![Group { name: m.note.clone(), rows }] }
}

/// Each European place gets a colour of its own (ESPN gives Europa and Conference the same
/// grey), and a short name: Champions League blue, Europa orange, Conference green.
pub const ZONE_UCL: [f32; 3] = [0.25, 0.52, 0.98];
pub const ZONE_UEL: [f32; 3] = [0.98, 0.58, 0.18];
pub const ZONE_UECL: [f32; 3] = [0.22, 0.78, 0.45];
fn zone(desc: &str, espn: [f32; 3]) -> ([f32; 3], String) {
    let d = desc.to_lowercase();
    let qual = d.contains("qualif") || d.contains("playoff") || d.contains("play-off");
    let light = |c: [f32; 3]| [c[0] + (1.0 - c[0]) * 0.45, c[1] + (1.0 - c[1]) * 0.45, c[2] + (1.0 - c[2]) * 0.45];
    let pick = |c: [f32; 3], name: &str, short: &str| if qual { (light(c), format!("{short} qualifying")) } else { (c, name.to_string()) };
    if d.contains("champions league") && !d.contains("afc") && !d.contains("caf") && !d.contains("concacaf") {
        pick(ZONE_UCL, "Champions League", "Champions Lg")
    } else if d.contains("europa league") {
        pick(ZONE_UEL, "Europa League", "Europa Lg")
    } else if d.contains("conference league") {
        pick(ZONE_UECL, "Conference League", "Conference")
    } else if d.contains("relegation playoff") || d.contains("relegation play-off") {
        ([1.0, 0.62, 0.62], "Relegation playoff".to_string())
    } else if d.contains("relegat") {
        ([0.95, 0.3, 0.33], "Relegation".to_string())
    } else {
        (espn, desc.to_string())
    }
}

/// Where a European league's table marks the Europa League but not the Conference League
/// (as ESPN does for England), the next place usually goes to the Conference League.
fn likely_conference(rows: &mut [Row]) {
    let has = |rows: &[Row], what: &str| rows.iter().any(|r| r.note.as_ref().is_some_and(|n| n.1.contains(what)));
    if !has(rows, "Europa") || has(rows, "Conference") {
        return;
    }
    let last = rows.iter().rposition(|r| r.note.as_ref().is_some_and(|n| n.1.contains("Europa") || n.1.contains("Champions")));
    if let Some(r) = last.and_then(|i| rows.get_mut(i + 1)).filter(|r| r.note.is_none()) {
        r.note = Some(([0.55, 0.86, 0.66], "Conference (likely)".to_string()));
    }
}

fn hex(s: &str) -> Option<[f32; 3]> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0])
}

/// Teams whose name matches: clubs and national teams.
fn search(q: &str, leagues: &[LeagueInfo], sport: &str) -> Vec<Hit> {
    if sport != "soccer" {
        return search_other(q, leagues, sport);
    }
    let path = format!("/apis/common/v3/search?query={}&type=team&sport=soccer&limit=25", encode(q.trim()));
    let v = match get_from("site.web.api.espn.com", &path) {
        Ok(v) => v,
        Err(e) => {
            util::log(&format!("football search: {e}"));
            return Vec::new();
        }
    };
    let mut out: Vec<Hit> = Vec::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let id = str_of(&i["id"]);
        let name = i["displayName"].as_str().unwrap_or("").to_string();
        if id.is_empty() || name.is_empty() || out.iter().any(|h| h.team.id == id) {
            continue;
        }
        let slug = i["defaultLeagueSlug"].as_str().or(i["league"].as_str()).unwrap_or("").to_string();
        let national = international(&slug);
        let lname = leagues.iter().find(|l| l.slug == slug).map(|l| l.name.clone()).unwrap_or_default();
        let women = slug.contains(".w.") || slug.contains("wwc") || slug.contains("wworld") || slug.contains("nwsl") || lname.to_lowercase().contains("women");
        let mut place = if national {
            let mut p = String::from(if women { "Women's national team" } else { "National team" });
            if !lname.is_empty() {
                p.push_str(" · ");
                p.push_str(&lname);
            }
            p
        } else {
            [country(&slug), lname.as_str()].iter().filter(|s| !s.is_empty() && **s != "International").cloned().collect::<Vec<_>>().join(" · ")
        };
        if women && !national && !place.contains("Women") {
            place = if place.is_empty() { "Women".into() } else { format!("{place} · Women") };
        }
        let name = name.trim().to_string();
        let abbr = i["abbreviation"].as_str().unwrap_or("").to_string();
        out.push(Hit { team: TeamRef { id, name, abbr, league: slug, national }, place });
    }
    // The team called exactly that first, then men's senior teams (what most searches mean),
    // then women's, then youth teams.
    let ql = q.trim().to_lowercase();
    out.sort_by_key(|h| {
        let n = h.team.name.to_lowercase();
        let youth = n.contains(" u1") || n.contains(" u2") || n.contains("olympic");
        let women = h.place.contains("Women");
        (n != ql) as u8 + (women as u8) * 2 + (youth as u8) * 4
    });
    out.truncate(12);
    out
}

/// Teams of any other sport: their id carries their league.
fn search_other(q: &str, leagues: &[LeagueInfo], sport: &str) -> Vec<Hit> {
    // Tennis, golf, racing and MMA follow players, not teams.
    let what = if kind(sport) == Kind::Team { "team" } else { "player" };
    let path = format!("/apis/common/v3/search?query={}&type={what}&sport={sport}&limit=25", encode(q.trim()));
    let v = match get_from("site.web.api.espn.com", &path) {
        Ok(v) => v,
        Err(e) => {
            util::log(&format!("sports search: {e}"));
            return Vec::new();
        }
    };
    let mut out: Vec<Hit> = Vec::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let raw = str_of(&i["id"]);
        // Where a player plays when ESPN doesn't say: MMA's is the UFC.
        let league = i["league"].as_str().or(i["defaultLeagueSlug"].as_str()).filter(|l| *l != sport).unwrap_or(match sport {
            "mma" => "ufc",
            "cricket" => "",
            _ => "",
        });
        let name = i["displayName"].as_str().unwrap_or("").trim().to_string();
        if raw.is_empty() || name.is_empty() || (league.is_empty() && sport != "cricket") {
            continue;
        }
        let slug = if league.is_empty() { format!("{sport}/") } else { format!("{sport}/{league}") };
        let id = team_key(&slug, &raw);
        if out.iter().any(|h| h.team.id == id) {
            continue;
        }
        // A team's logo; a player's flag (small, it reads better than a face).
        if let Some(h) = i["logos"][0]["href"].as_str().or(i["flag"]["href"].as_str()) {
            note_logo(&id, h);
        }
        let slug = if league.is_empty() { String::new() } else { slug };
        let place = leagues.iter().find(|l| l.slug == slug).map(|l| l.name.clone()).or(i["label"].as_str().map(String::from)).unwrap_or_default();
        let abbr = i["abbreviation"].as_str().unwrap_or("").to_string();
        out.push(Hit { team: TeamRef { id, name, abbr, league: slug, national: false }, place });
    }
    // The team called exactly that first, then the big leagues' teams before college ones.
    let ql = q.trim().to_lowercase();
    out.sort_by_key(|h| ((h.team.name.to_lowercase() != ql) as u8) + (!h.team.league.is_empty() && group(&h.team.league) != "Professional") as u8 * 2 + h.place.to_lowercase().contains("women") as u8 * 2 + (h.place.contains("Under") || h.team.name.contains("Under-")) as u8 * 4);
    out.truncate(12);
    out
}

/// A team's crest, small, from ESPN's image server (kept on disk after the first time).
pub fn crest(id: &str) -> Option<Art> {
    let dir = util::real_config_dir().join("football-crests");
    let _ = std::fs::create_dir_all(&dir);
    // The versions made for dark backgrounds (a navy crest turns white), kept apart from the
    // plain ones.
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    let file = dir.join(format!("{safe}-dark.png"));
    let bytes = match std::fs::read(&file) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => return None,
        Err(_) => {
            let paths = match id.strip_prefix("lg") {
                // Another sport's league: its logo's own path.
                Some(p) if p.starts_with('/') => vec![p.replace("/500/", "/500-dark/"), p.to_string()],
                Some(n) => vec![format!("/i/leaguelogos/soccer/500-dark/{n}.png"), format!("/i/leaguelogos/soccer/500/{n}.png")],
                None => match id.split_once(':') {
                    // Another sport's team: where ESPN said its logo is, else its number in
                    // the league's folder.
                    Some((league, raw)) => {
                        let mut v = Vec::new();
                        if let Some(p) = logos().lock().ok().and_then(|m| m.get(id).cloned()) {
                            v.push(p.replace("/500/", "/500-dark/"));
                            v.push(p);
                        }
                        let sport = team_sport(id);
                        match kind(sport) {
                            // A player: a face, when there's no flag to show.
                            Kind::Duel | Kind::Field => {
                                let dir = match sport {
                                    "racing" => "rpm",
                                    s => s,
                                };
                                v.push(format!("/i/headshots/{dir}/players/full/{raw}.png"));
                            }
                            Kind::Team => {
                                let l = league.split_once('/').map(|x| x.1).unwrap_or(league);
                                let dir = if sport == "cricket" {
                                    "cricket"
                                } else if l.contains("college") {
                                    "ncaa"
                                } else if sport.starts_with("rugby") {
                                    "rugby/teams"
                                } else {
                                    l
                                };
                                v.push(format!("/i/teamlogos/{dir}/500-dark/{raw}.png"));
                                v.push(format!("/i/teamlogos/{dir}/500/{raw}.png"));
                            }
                        }
                        v
                    }
                    None => vec![format!("/i/teamlogos/soccer/500-dark/{id}.png"), format!("/i/teamlogos/soccer/500/{id}.png")],
                },
            };
            let got = paths.iter().find_map(|p| {
                let path = format!("/combiner/i?img={p}&w=64&h=64");
                let (status, body) = crate::usage::https_get("a.espncdn.com", &path, String::from("Accept: image/png,image/*\r\n")).ok()?;
                (status == 200 && !body.is_empty()).then_some(body)
            });
            match got {
                Some(body) => {
                    let _ = std::fs::write(&file, &body);
                    body
                }
                None => {
                    // No crest for this team: remember, so it isn't asked for again.
                    let _ = std::fs::write(&file, b"");
                    return None;
                }
            }
        }
    };
    crate::imaging::decode(&bytes, 64).ok()
}

// ---------- the thread ----------

pub enum Cmd {
    Follows(Follows),
    /// Teams called this, in this sport.
    Search(String, String),
    /// Crests wanted for these teams.
    Crests(Vec<String>),
    /// Fetch everything again now.
    Refresh,
    /// One match in full: its league and id.
    Sheet(String, String),
}

pub fn spawn(follows: Follows) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    // Crests come from a thread of their own, so a slow image never holds up a score.
    let (ctx, crx) = channel::<String>();
    let _ = std::thread::Builder::new().name("football-crests".into()).spawn(move || {
        // WIC decodes the images: COM first.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let mut done: HashSet<String> = HashSet::new();
        while let Ok(id) = crx.recv() {
            if done.insert(id.clone()) {
                let art = crest(&id);
                events::send(Event::FootballCrest(id, art));
            }
        }
    });
    let _ = std::thread::Builder::new().name("football".into()).spawn(move || {
        let mut w = Worker { follows, ..Worker::default() };
        w.load_catalog();
        loop {
            let wait = w.step();
            match rx.recv_timeout(wait) {
                Ok(cmd) => {
                    let mut cmds = vec![cmd];
                    cmds.extend(rx.try_iter());
                    for c in cmds {
                        match c {
                            Cmd::Crests(ids) => {
                                for id in ids {
                                    let _ = ctx.send(id);
                                }
                            }
                            c => w.handle(c),
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}

#[derive(Default)]
struct Worker {
    follows: Follows,
    catalog: Vec<LeagueInfo>,
    matches: HashMap<String, Match>,
    tables: HashMap<String, Table>,
    full_at: Option<Instant>,
    live_at: Option<Instant>,
    loaded: bool,
    error: Option<String>,
    /// Moments already carded: "id kind…".
    sent: HashSet<String>,
    /// When a golf leaderboard was last read live (it's big: every few minutes is plenty).
    golf_at: Option<Instant>,
    golf_full_at: Option<Instant>,
    /// Followed leagues' seasons (start, end), and when each was last read whole.
    seasons: HashMap<String, (i64, i64)>,
    season_at: HashMap<String, Instant>,
    /// Leagues whose whole season is still to read.
    season_queue: Vec<String>,
}

impl Worker {
    fn load_catalog(&mut self) {
        self.catalog = leagues();
        events::send(Event::FootballLeagues(self.catalog.clone()));
        let mut got = false;
        for sp in SPORTS {
            let fresh = std::fs::metadata(leagues_cache(sp.key))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age < Duration::from_secs(7 * 86_400));
            if fresh {
                continue;
            }
            match get(&format!("/apis/site/v2/leagues/dropdown?sport={}&limit=500", sp.key)) {
                Ok(v) => {
                    if !parse_leagues(&v, sp.key).is_empty() {
                        let _ = std::fs::write(leagues_cache(sp.key), v.to_string());
                        got = true;
                    }
                }
                Err(e) => util::log(&format!("{} leagues: {e}", sp.name)),
            }
        }
        if got {
            self.catalog = leagues();
            events::send(Event::FootballLeagues(self.catalog.clone()));
        }
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Follows(f) => {
                if f != self.follows {
                    self.follows = f;
                    self.full_at = None;
                    self.golf_full_at = None;
                    self.season_at.clear();
                }
            }
            Cmd::Search(q, sport) => {
                // Cricket's catalog misses most competitions: ask ESPN for those matching, and
                // keep any new ones (they show with the leagues the search finds).
                if sport == "cricket" && q.trim().chars().count() >= 3 {
                    let new: Vec<LeagueInfo> = search_leagues_online(&q, &sport).into_iter().filter(|l| !self.catalog.iter().any(|x| x.slug == l.slug)).collect();
                    if !new.is_empty() {
                        save_found(&new);
                        self.catalog.extend(new);
                        events::send(Event::FootballLeagues(self.catalog.clone()));
                    }
                }
                let hits = if q.trim().chars().count() >= 2 { search(&q, &self.catalog, &sport) } else { Vec::new() };
                events::send(Event::FootballSearch(q, hits));
            }
            Cmd::Crests(_) => {}
            Cmd::Sheet(league, id) => {
                // Its own thread: a slow summary never holds up the scores.
                let _ = std::thread::Builder::new().name("football-sheet".into()).spawn(move || {
                    events::send(Event::FootballSheet(crate::matchsheet::fetch(&league, &id)));
                });
            }
            Cmd::Refresh => {
                self.full_at = None;
                self.live_at = None;
                self.golf_full_at = None;
            }
        }
    }

    /// A match the island cares about: one of your teams plays, or it's in a league you follow.
    fn wanted(&self, m: &Match) -> bool {
        self.watched(m) || self.follows.follows_league(&m.league)
    }

    /// One of your teams (or players) plays in it (league-only matches get no cards).
    fn watched(&self, m: &Match) -> bool {
        self.follows.in_match(m)
    }

    /// Fetch what's due, send what changed; how long to wait before looking again.
    fn step(&mut self) -> Duration {
        let mut ups = Vec::new();
        let mut changed = false;
        if self.follows.is_empty() {
            if !self.matches.is_empty() || !self.tables.is_empty() || !self.loaded {
                self.matches.clear();
                self.tables.clear();
                self.loaded = true;
                self.send();
            }
            return FULL_EVERY;
        }
        if self.full_at.is_none_or(|t| t.elapsed() >= FULL_EVERY) {
            self.full(&mut ups);
            self.full_at = Some(Instant::now());
            self.loaded = true;
            changed = true;
        } else if !self.season_queue.is_empty() {
            // Once what's near is out: a followed league's whole season, one league a step.
            let slug = self.season_queue.remove(0);
            self.read_season(&slug, &mut ups);
            changed = true;
        }
        if self.any_live() && self.live_at.is_none_or(|t| t.elapsed() >= LIVE_EVERY) {
            changed |= self.poll_live(&mut ups);
            self.live_at = Some(Instant::now());
        }
        self.soon(&mut ups);
        if changed {
            self.send();
        }
        if !ups.is_empty() {
            events::send(Event::FootballMoments(ups));
        }
        if !self.season_queue.is_empty() {
            return Duration::from_millis(300);
        }
        self.next_wait()
    }

    /// A league's whole season, a month at a time (gently: a quarter second between).
    fn read_season(&mut self, slug: &str, ups: &mut Vec<Update>) {
        let now = now_unix();
        let (a, b) = self.seasons.get(slug).copied().unwrap_or((now - 120 * 86_400, now + 120 * 86_400));
        let base = format!("/apis/site/v2/sports/{}/scoreboard", api_path(slug));
        let name = self.follows.leagues.iter().find(|l| l.slug == slug).map(|l| l.name.clone()).unwrap_or_default();
        let mut n = 0;
        for mo in season_months(a, b) {
            std::thread::sleep(Duration::from_millis(250));
            match get(&format!("{base}?dates={mo}&limit=1000")) {
                Ok(v) => {
                    let lname = v["leagues"][0]["abbreviation"].as_str().filter(|a| !a.is_empty()).or(v["leagues"][0]["name"].as_str()).unwrap_or(&name).to_string();
                    for m in parse_board(&v, slug, &lname) {
                        n += 1;
                        self.merge(m, ups);
                    }
                }
                Err(e) => util::log(&format!("season {slug} {mo}: {e}")),
            }
        }
        self.season_at.insert(slug.to_string(), Instant::now());
        util::log(&format!("football: {slug} season, {n} matches"));
    }

    fn send(&self) {
        let mut matches: Vec<Match> = self.matches.values().cloned().collect();
        matches.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        let tables = self.follows.leagues.iter().filter_map(|l| self.tables.get(&l.slug).cloned()).collect();
        events::send(Event::Football(Data { matches, tables, loaded: self.loaded, error: self.error.clone() }));
    }

    /// A followed match is on now, or about to start (or should have, and isn't over).
    fn live_ish(&self, m: &Match) -> bool {
        let now = now_unix();
        match m.state {
            State::Live => true,
            State::Pre => m.start - now <= 10 * 60 && now - m.start <= 4 * 3600,
            _ => false,
        }
    }

    fn any_live(&self) -> bool {
        self.matches.values().any(|m| self.live_ish(m))
    }

    fn next_wait(&self) -> Duration {
        let full_left = self.full_at.map(|t| FULL_EVERY.saturating_sub(t.elapsed())).unwrap_or(Duration::ZERO);
        if self.any_live() {
            return LIVE_EVERY.min(full_left).max(Duration::from_secs(5));
        }
        // Wake in time for the next kick-off (and the card before your favourite's).
        let now = now_unix();
        let next = self
            .matches
            .values()
            .filter(|m| m.state == State::Pre && m.start > now)
            .map(|m| m.start - now - if self.is_fav_match(m) { SOON_MIN * 60 + 30 } else { 10 * 60 })
            .filter(|s| *s > 0)
            .min();
        let mut wait = full_left;
        if let Some(s) = next {
            wait = wait.min(Duration::from_secs(s as u64));
        }
        wait.max(Duration::from_secs(5))
    }

    fn is_fav_match(&self, m: &Match) -> bool {
        self.follows.favourite.as_ref().is_some_and(|f| m.has(&f.id))
    }

    fn full(&mut self, ups: &mut Vec<Update>) {
        let now = now_unix();
        let mut error = None;
        let mut seen: HashSet<String> = HashSet::new();
        for t in self.follows.all_teams() {
            // Players and cricket teams have no schedule of their own: their matches come
            // from their leagues' scoreboards (below).
            let sp = team_sport(&t.id);
            if sp == "cricket" || kind(sp) != Kind::Team {
                continue;
            }
            let (league, raw) = team_parts(&t.id);
            // Football's schedules span every competition (two calls: results, then fixtures);
            // other sports' are the season in their league.
            let qs = if league == "soccer/all" {
                vec![format!("{SITE}/all/teams/{raw}/schedule"), format!("{SITE}/all/teams/{raw}/schedule?fixture=true")]
            } else {
                vec![format!("/apis/site/v2/sports/{league}/teams/{raw}/schedule")]
            };
            let lname = self.catalog.iter().find(|l| l.slug == league).map(|l| l.name.clone()).unwrap_or_default();
            let ctx = (league != "soccer/all").then(|| (league.clone(), lname));
            for q in qs {
                match get(&q) {
                    Ok(v) => {
                        for e in v["events"].as_array().into_iter().flatten() {
                            if let Some(m) = parse_event(e, ctx.as_ref().map(|(a, b)| (a.as_str(), b.as_str()))) {
                                if m.start >= now - KEEP_TEAM_BACK && m.start <= now + KEEP_AHEAD {
                                    seen.insert(m.id.clone());
                                    self.merge(m, ups);
                                }
                            }
                        }
                    }
                    Err(e) => error = Some(format!("{}: {e}", t.name)),
                }
            }
        }
        // The scoreboards to read: the leagues you follow, the tours and series your players
        // and cricket teams play in.
        let mut boards: Vec<(String, String)> = self.follows.leagues.iter().map(|l| (l.slug.clone(), l.name.clone())).collect();
        for t in self.follows.all_teams() {
            if kind(team_sport(&t.id)) != Kind::Team && !t.league.is_empty() && !boards.iter().any(|(s, _)| *s == t.league) {
                let name = self.catalog.iter().find(|l| l.slug == t.league).map(|l| l.name.clone()).unwrap_or_default();
                boards.push((t.league.clone(), name));
            }
        }
        // A cricket team's tours this season, by name ("England in Australia ODI Series").
        for t in self.follows.all_teams().iter().filter(|t| team_sport(&t.id) == "cricket") {
            for l in cricket_series(&t.name, &self.catalog, now) {
                if !boards.iter().any(|(s, _)| *s == l.slug) {
                    boards.push((l.slug.clone(), l.name.clone()));
                }
            }
        }
        if self.follows.all_teams().iter().any(|t| team_sport(&t.id) == "cricket") {
            // Today's cricket everywhere: the series your teams are playing in now.
            match get_from("site.web.api.espn.com", "/apis/site/v2/sports/cricket/scorepanel") {
                Ok(v) => {
                    for g in v["scores"].as_array().into_iter().flatten() {
                        let lg = &g["leagues"][0];
                        let sid = str_of(&lg["id"]);
                        if sid.is_empty() {
                            continue;
                        }
                        let slug = format!("cricket/{sid}");
                        let name = lg["abbreviation"].as_str().filter(|a| !a.is_empty()).or(lg["name"].as_str()).unwrap_or("").to_string();
                        let ms: Vec<Match> = g["events"].as_array().into_iter().flatten().filter_map(|e| parse_event(e, Some((&slug, &name)))).collect();
                        if ms.iter().any(|m| self.watched(m)) && !boards.iter().any(|(s, _)| *s == slug) {
                            boards.push((slug, name));
                        }
                    }
                }
                Err(e) => util::log(&format!("cricket scores: {e}")),
            }
        }
        let golf_due = self.golf_full_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(3600));
        for (slug, name) in boards {
            if sport_of(&slug) == "golf" {
                // A megabyte a leaderboard: hourly is plenty (live, every ten minutes).
                if !golf_due {
                    continue;
                }
                self.golf_full_at = Some(Instant::now());
            }
            // A league you follow, of a team sport: its whole season, every few hours (the
            // week around now comes every time, below).
            let whole = self.follows.follows_league(&slug) && kind(sport_of(&slug)) == Kind::Team && sport_of(&slug) != "cricket";
            if whole && self.season_at.get(&slug).is_none_or(|t| t.elapsed() >= SEASON_EVERY) && !self.season_queue.contains(&slug) {
                // Its whole season comes after (a league a step), so what's near shows first.
                self.season_queue.push(slug.clone());
            }
            for q in board_paths(&slug, now) {
                match get(&q) {
                    Ok(v) => {
                        let lname = v["leagues"][0]["abbreviation"].as_str().filter(|a| !a.is_empty()).or(v["leagues"][0]["name"].as_str()).unwrap_or(&name).to_string();
                        let mut ms = parse_board(&v, &slug, &lname);
                        if sport_of(&slug) == "golf" {
                            ms.extend(parse_calendar(&v, &slug, &lname, now));
                        }
                        if whole {
                            if let Some(se) = season_of(&v) {
                                self.seasons.insert(slug.clone(), se);
                            }
                        }
                        for m in ms {
                            seen.insert(m.id.clone());
                            self.merge(m, ups);
                        }
                    }
                    Err(e) => error = Some(format!("{name}: {e}")),
                }
            }
            if !self.follows.follows_league(&slug) {
                continue;
            }
            match kind(sport_of(&slug)) {
                // Golf has no table: the latest tournament's leaderboard stands in.
                Kind::Field if sport_of(&slug) == "golf" => {
                    let latest = self.matches.values().filter(|m| m.league == slug && !m.field.is_empty()).max_by_key(|m| m.start).cloned();
                    if let Some(m) = latest {
                        self.tables.insert(slug.clone(), leaderboard(&m));
                    }
                }
                Kind::Duel => {}
                _ => match get(&format!("/apis/v2/sports/{}/standings", api_path(&slug))) {
                    Ok(v) => {
                        if let Some(t) = parse_table(&v, &slug, &name) {
                            self.tables.insert(slug.clone(), t);
                        }
                    }
                    Err(e) => util::log(&format!("table {slug}: {e}")),
                },
            }
        }
        // Forget what you no longer follow, and what's out of range.
        // A followed league's season is kept whole.
        let in_season = |m: &Match| self.follows.follows_league(&m.league) && self.seasons.get(&m.league).is_some_and(|&(a, b)| m.start >= a - 86_400 && m.start <= b + 86_400);
        let keep: Vec<String> = self
            .matches
            .values()
            .filter(|m| self.wanted(m) && (in_season(m) || (m.start >= now - if self.watched(m) { KEEP_TEAM_BACK } else { KEEP_BACK } && m.start <= now + KEEP_AHEAD)))
            .map(|m| m.id.clone())
            .collect();
        let followed: Vec<String> = self.follows.leagues.iter().map(|l| l.slug.clone()).collect();
        self.seasons.retain(|s, _| followed.contains(s));
        self.season_at.retain(|s, _| followed.contains(s));
        self.season_queue.retain(|s| followed.contains(s));
        self.matches.retain(|id, _| keep.contains(id));
        let slugs: Vec<String> = self.follows.leagues.iter().map(|l| l.slug.clone()).collect();
        self.tables.retain(|s, _| slugs.contains(s));
        if let Some(e) = &error {
            util::log(&format!("football: {e}"));
        }
        self.error = error;
        util::log(&format!("football: {} matches, {} tables ({} fetched)", self.matches.len(), self.tables.len(), seen.len()));
    }

    /// The scoreboards of the days with a followed match on now.
    fn poll_live(&mut self, ups: &mut Vec<Update>) -> bool {
        let targets: Vec<(String, String, i64, String)> = self
            .matches
            .values()
            .filter(|m| self.live_ish(m))
            .map(|m| (m.league.clone(), m.league_name.clone(), m.start, m.id.clone()))
            .collect();
        let mut asked: HashSet<(String, String)> = HashSet::new();
        let mut found: HashSet<String> = HashSet::new();
        let mut changed = false;
        for (league, lname, start, id) in &targets {
            if found.contains(id) || league.is_empty() {
                continue;
            }
            // ESPN files a match under its US date, which can be the day before the UTC one.
            // Other shapes of sport: the scoreboard as it is now.
            let sp = sport_of(league);
            if sp == "golf" {
                if self.golf_at.is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
                    continue;
                }
                self.golf_at = Some(Instant::now());
            }
            let days: Vec<String> = if kind(sp) == Kind::Team && sp != "cricket" { vec![ymd(*start), ymd(start - 86_400)] } else { vec![String::new()] };
            for day in days {
                if found.contains(id) || !asked.insert((league.clone(), day.clone())) {
                    continue;
                }
                let base = format!("/apis/site/v2/sports/{}/scoreboard", api_path(league));
                let q = if day.is_empty() { base } else { format!("{base}?dates={day}") };
                let Ok(v) = get(&q) else { continue };
                for m in parse_board(&v, league, lname) {
                    if self.matches.contains_key(&m.id) {
                        found.insert(m.id.clone());
                        changed |= self.merge(m, ups);
                    }
                }
            }
        }
        changed
    }

    /// Take in a fresh copy of a match; note the moments since the last copy.
    fn merge(&mut self, mut new: Match, ups: &mut Vec<Update>) -> bool {
        let Some(old) = self.matches.get(&new.id).cloned() else {
            self.matches.insert(new.id.clone(), new);
            return true;
        };
        // A schedule's copy can lag behind the scoreboard's, and has no scorers.
        if new.state.rank() < old.state.rank() {
            return false;
        }
        let (oh, oa) = old.scores();
        let (nh, na) = new.scores();
        if new.state == old.state && nh + na < oh + oa {
            return false;
        }
        if new.goals.is_empty() && (nh, na) == (oh, oa) {
            new.goals = old.goals.clone();
        }
        if new.reds.is_empty() {
            new.reds = old.reds.clone();
        }
        if new == old {
            return false;
        }
        if self.watched(&new) {
            self.moments(&old, &new, ups);
        }
        self.matches.insert(new.id.clone(), new);
        true
    }

    fn card(&mut self, key: String, what: Moment, m: &Match, home_scored: Option<bool>, ups: &mut Vec<Update>) {
        if self.sent.insert(key) {
            ups.push(Update { what, m: m.clone(), home_scored });
        }
    }

    fn moments(&mut self, old: &Match, new: &Match, ups: &mut Vec<Update>) {
        // Only a match being played (or just over): a season's old results, read again,
        // bring no cards.
        if new.state != State::Live && old.state != State::Live {
            return;
        }
        let id = &new.id;
        if old.state == State::Pre && new.state == State::Live {
            self.card(format!("{id} ko"), Moment::Kickoff, new, None, ups);
        }
        let (oh, oa) = old.scores();
        let (nh, na) = new.scores();
        // A card for each score only where scores are few (football, ice hockey, lacrosse):
        // a basketball game scores every minute.
        let few = matches!(sport_of(&new.league), "soccer" | "hockey" | "lacrosse");
        if few && matches!(new.state, State::Live | State::Post) && (nh > oh || na > oa) {
            let home_scored = nh > oh;
            let team = if home_scored { &new.home.id } else { &new.away.id };
            // The scorer, once the scoreboard lists as many goals as the score says.
            let scorer = if new.goals.len() as u32 == nh + na {
                new.goals.iter().rev().find(|g| (g.team == *team) != g.own).or(new.goals.last()).cloned()
            } else {
                None
            };
            self.card(format!("{id} {nh}-{na}"), Moment::Goal(scorer), new, Some(home_scored), ups);
        }
        for r in &new.reds {
            if !old.reds.contains(r) {
                self.card(format!("{id} red {} {}", r.0, r.1), Moment::Red(r.0.clone(), r.1.clone(), r.2.clone()), new, None, ups);
            }
        }
        if new.state == State::Live && new.detail == "HT" && old.detail != "HT" && self.is_fav_match(new) {
            self.card(format!("{id} ht"), Moment::HalfTime, new, None, ups);
        }
        if old.state == State::Live && new.state == State::Post {
            self.card(format!("{id} ft"), Moment::FullTime, new, None, ups);
        }
    }

    /// Your favourite team kicks off soon.
    fn soon(&mut self, ups: &mut Vec<Update>) {
        let now = now_unix();
        let due: Vec<Match> = self
            .matches
            .values()
            .filter(|m| m.state == State::Pre && self.is_fav_match(m) && m.start > now && m.start - now <= SOON_MIN * 60)
            .cloned()
            .collect();
        for m in due {
            let mins = ((m.start - now) as f64 / 60.0).round() as i64;
            self.card(format!("{} soon", m.id), Moment::Soon(mins.max(1)), &m, None, ups);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_parse() {
        assert_eq!(parse_time("1970-01-02T00:00Z"), Some(86_400));
        assert_eq!(parse_time("2026-12-20T16:30Z"), parse_time("2026-12-20T16:30:00Z"));
        assert_eq!(ymd(parse_time("2026-12-20T16:30Z").unwrap()), "20261220");
    }

    #[test]
    fn follows_keep_one_favourite() {
        let a = TeamRef { id: "1".into(), name: "A".into(), ..Default::default() };
        let b = TeamRef { id: "2".into(), name: "B".into(), ..Default::default() };
        let mut f = Follows::default();
        f.toggle_team(a.clone());
        f.set_favourite(a.clone());
        assert!(f.is_favourite("1") && f.teams.is_empty());
        f.set_favourite(b.clone());
        assert!(f.is_favourite("2") && f.follows_team("1"));
        f.clear_favourite();
        assert!(f.favourite.is_none() && f.follows_team("2") && f.follows_team("1"));
    }

    #[test]
    fn scoreboard_event_parses() {
        let v: Value = serde_json::from_str(
            r#"{"id":"9","date":"2026-12-13T14:00Z","status":{"displayClock":"67'","type":{"state":"in","name":"STATUS_IN_PROGRESS","shortDetail":"67'"}},
            "competitions":[{"competitors":[
              {"homeAway":"home","score":"2","team":{"id":"359","displayName":"Arsenal","shortDisplayName":"Arsenal","abbreviation":"ARS"}},
              {"homeAway":"away","score":"1","team":{"id":"349","displayName":"AFC Bournemouth","shortDisplayName":"Bournemouth","abbreviation":"BOU"}}],
              "details":[{"type":{"text":"Penalty - Scored"},"clock":{"displayValue":"9'"},"scoringPlay":true,"penaltyKick":true,"team":{"id":"359"},"athletesInvolved":[{"displayName":"Kai Havertz"}]},
                         {"type":{"text":"Red Card"},"clock":{"displayValue":"50'"},"redCard":true,"team":{"id":"349"},"athletesInvolved":[{"displayName":"X"}]}]}],
            "links":[{"href":"https://www.espn.com/soccer/match/_/gameId/9"}]}"#,
        )
        .unwrap();
        let m = parse_event(&v, Some(("eng.1", "Premier League"))).unwrap();
        assert_eq!(m.state, State::Live);
        assert_eq!(m.scores(), (2, 1));
        assert_eq!(m.detail, "67'");
        assert_eq!(m.goals.len(), 1);
        assert!(m.goals[0].pen);
        assert_eq!(m.reds.len(), 1);
        assert_eq!(m.line(), "Arsenal 2–1 Bournemouth");
    }

    #[test]
    fn goal_moments_card_once() {
        let mut w = Worker::default();
        w.follows.set_favourite(TeamRef { id: "359".into(), name: "Arsenal".into(), ..Default::default() });
        let base = Match {
            id: "9".into(),
            league: "eng.1".into(),
            league_name: "Premier League".into(),
            start: 0,
            state: State::Pre,
            detail: String::new(),
            home: Side { id: "359".into(), short: "Arsenal".into(), ..Default::default() },
            away: Side { id: "349".into(), short: "Bournemouth".into(), ..Default::default() },
            goals: vec![],
            reds: vec![],
            link: String::new(),
            venue: String::new(),
            note: String::new(),
            field: Vec::new(),
        };
        let mut ups = Vec::new();
        w.merge(base.clone(), &mut ups);
        let mut live = base.clone();
        live.state = State::Live;
        live.home.score = Some(1);
        live.away.score = Some(0);
        w.merge(live.clone(), &mut ups);
        // The same goal again (a lagging copy) brings no second card.
        w.merge(live.clone(), &mut ups);
        let kinds: Vec<_> = ups.iter().map(|u| u.what.clone()).collect();
        assert_eq!(kinds, vec![Moment::Kickoff, Moment::Goal(None)]);
        assert_eq!(ups[1].home_scored, Some(true));
        // A copy from before kick-off is ignored.
        assert!(!w.merge(base, &mut ups));
    }

    /// Asks ESPN for real: `cargo test live_espn -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_espn() {
        let mut w = Worker::default();
        w.follows.set_favourite(TeamRef { id: "359".into(), name: "Arsenal".into(), ..Default::default() });
        w.follows.teams.push(TeamRef { id: "628".into(), name: "Australia".into(), national: true, ..Default::default() });
        w.follows.leagues.push(LeagueRef { slug: "eng.1".into(), name: "Premier League".into() });
        w.follows.leagues.push(LeagueRef { slug: "uefa.champions".into(), name: "Champions League".into() });
        let mut ups = Vec::new();
        w.full(&mut ups);
        let mut ms: Vec<&Match> = w.matches.values().collect();
        ms.sort_by_key(|m| m.start);
        for m in ms.iter().filter(|m| m.has("359")) {
            println!("{} {:?} {} {} [{}] goals={}", day(m.start), m.state, m.detail, m.line(), m.league_name, m.goals.len());
        }
        println!("{} matches in all", ms.len());
        assert!(ms.iter().any(|m| m.has("359") && m.state == State::Pre), "no Arsenal fixture");
        assert!(ms.iter().any(|m| m.has("359") && m.state == State::Post), "no Arsenal result");
        for t in w.tables.values() {
            let g = &t.groups[0];
            println!("{} · {} groups · {} rows · top: {} {} pts · note {:?}", t.name, t.groups.len(), g.rows.len(), g.rows[0].name, g.rows[0].pts, g.rows[0].note.as_ref().map(|n| &n.1));
        }
        assert_eq!(w.tables.get("eng.1").map(|t| t.groups[0].rows.len()), Some(20));
        assert!(w.tables.get("uefa.champions").is_some_and(|t| t.groups[0].rows.len() >= 32));
        let hits = search("australia", &known_leagues(), "soccer");
        for h in &hits {
            println!("hit {} ({}) · {} · national={}", h.team.name, h.team.id, h.place, h.team.national);
        }
        assert!(hits.iter().any(|h| h.team.national && h.place.starts_with("National team")));
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let art = crest("359").expect("Arsenal's crest");
        println!("crest {}x{}", art.w, art.h);
        assert!(ups.is_empty(), "the first fetch makes no cards");
    }

    #[test]
    fn leagues_by_country() {
        let all = known_leagues();
        let hits = find_leagues(&all, "england");
        assert_eq!(hits.first().map(|l| l.slug.as_str()), Some("eng.1"));
        assert!(international("fifa.world") && !international("uefa.champions"));
        // Searching a continent finds its competitions.
        assert_eq!(find_leagues(&all, "europe").first().map(|l| l.slug.as_str()), Some("uefa.champions"));
    }

    #[test]
    fn sports_carry_their_league() {
        assert_eq!(sport_of("eng.1"), "soccer");
        assert_eq!(sport_of("basketball/nba"), "basketball");
        assert_eq!(api_path("eng.1"), "soccer/eng.1");
        assert_eq!(api_path("hockey/nhl"), "hockey/nhl");
        assert_eq!(team_key("eng.1", "359"), "359");
        assert_eq!(team_key("basketball/nba", "13"), "basketball/nba:13");
        assert_eq!(team_parts("basketball/nba:13"), ("basketball/nba".to_string(), "13"));
        assert_eq!(team_parts("359"), ("soccer/all".to_string(), "359"));
        assert_eq!(team_sport("australian-football/afl:4"), "australian-football");
        assert_eq!(group("basketball/mens-college-basketball"), "College");
        assert_eq!(group("basketball/nba"), "Professional");
        assert_eq!(image_path("https://a.espncdn.com/combiner/i?img=/i/teamlogos/leagues/500/fiba.png&w=40"), Some("/i/teamlogos/leagues/500/fiba.png".into()));
    }

    #[test]
    fn zones_named_and_coloured() {
        let g = [0.7, 0.75, 0.8];
        assert_eq!(zone("Champions League", g).0, ZONE_UCL);
        assert_eq!(zone("Champions League qualifying", g).1, "Champions Lg qualifying");
        assert_eq!(zone("Europa League", g).0, ZONE_UEL);
        assert_eq!(zone("Conference League qualifying", g).1, "Conference qualifying");
        assert_eq!(zone("Relegation", g).1, "Relegation");
        assert_eq!(zone("Relegated", g).1, "Relegation");
        assert_eq!(zone("Relegation playoff", g).1, "Relegation playoff");
        assert_eq!(zone("AFC Champions League Elite", g).0, g);
        let row = |rank: u32, note: Option<&str>| Row { rank, id: rank.to_string(), name: String::new(), abbr: String::new(), p: 0, w: 0, d: 0, l: 0, gd: 0, pts: 0, pct: None, gb: None, otl: 0, text: None, note: note.map(|n| zone(n, g)) };
        let mut rows = vec![row(1, Some("Champions League")), row(2, Some("Europa League")), row(3, None), row(4, None)];
        likely_conference(&mut rows);
        assert_eq!(rows[2].note.as_ref().map(|n| n.1.as_str()), Some("Conference (likely)"));
        assert!(rows[3].note.is_none());
    }

    #[test]
    fn all_leagues_grouped() {
        let v = all_leagues(&known_leagues());
        assert_eq!(v.len(), known_leagues().len());
        // Continents first (FIFA, then UEFA), then countries A to Z, the top flight first.
        assert_eq!(v[0].slug, "fifa.world");
        assert_eq!(v[1].slug, "uefa.champions");
        let aus = v.iter().position(|l| l.slug == "aus.1").unwrap();
        let eng1 = v.iter().position(|l| l.slug == "eng.1").unwrap();
        let eng2 = v.iter().position(|l| l.slug == "eng.2").unwrap();
        assert!(aus < eng1 && eng1 + 1 == eng2);
        assert_eq!(group("concacaf.gold"), "North & Central America (CONCACAF)");
        assert_eq!(group("global.something"), "Other competitions");
    }

    #[test]
    fn new_sports_by_kind() {
        assert_eq!(kind("tennis"), Kind::Duel);
        assert_eq!(kind("golf"), Kind::Field);
        assert_eq!(kind("cricket"), Kind::Team);
        // Players and cricket teams keep one id across leagues.
        assert_eq!(team_key("tennis/atp", "3782"), "tennis:3782");
        assert_eq!(team_key("cricket/8044", "509670"), "cricket:509670");
        assert_eq!(team_sport("racing:4665"), "racing");
        let now = 1_797_000_000; // Dec 2026
        let paths = board_paths("racing/f1", now);
        assert_eq!(paths.len(), 1);
        assert!(paths[0].contains("?dates=2026") && paths[0].contains('-'));
        assert!(board_paths("cricket/8044", now).iter().all(|p| p.contains("limit=300")));
        // Football's week, by the month (ESPN refuses its ranges); a season, month by month.
        let p = board_paths("soccer/eng.1", now);
        assert!(!p.is_empty() && p.iter().all(|q| q.contains("?dates=2026") && !q.contains('-')));
        let ms = season_months(parse_time("2026-08-01T04:00Z").unwrap(), parse_time("2027-06-01T03:59Z").unwrap());
        assert_eq!(ms.first().map(String::as_str), Some("202608"));
        assert_eq!(ms.last().map(String::as_str), Some("202706"));
        assert_eq!(ms.len(), 11);
        let cat: Vec<LeagueInfo> = ["England in Australia ODI Series 2026/27", "Australia Women in South Africa ODI Series 2026/27", "Australia in Pakistan T20I Series 2025/26", "Australia in Zimbabwe ODI Series 2019", "South Africa in India Test Series 2026/27"]
            .iter()
            .enumerate()
            .map(|(k, n)| LeagueInfo { slug: format!("cricket/{k}"), name: n.to_string(), country: String::new(), logo: String::new() })
            .collect();
        let got: Vec<&str> = cricket_series("Australia", &cat, now).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(got, ["England in Australia ODI Series 2026/27", "Australia in Pakistan T20I Series 2025/26"]);
    }

    #[test]
    fn cricket_competitions_found() {
        let all = known_leagues();
        assert_eq!(find_leagues(&all, "ipl")[0].name, "Indian Premier League");
        assert_eq!(find_leagues(&all, "bbl")[0].name, "Big Bash League");
        assert_eq!(find_leagues(&all, "WBBL")[0].name, "Women's Big Bash League");
        // The franchise leagues lead cricket's list, the IPL first.
        let cricket: Vec<LeagueInfo> = all_leagues(&all).into_iter().filter(|l| sport_of(&l.slug) == "cricket").collect();
        assert_eq!(cricket[0].slug, "cricket/8048");
        assert_eq!(cricket[0].country, "Franchise leagues");
    }
}
