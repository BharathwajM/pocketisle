//! One match in full, from ESPN's match summary: the team stats, the lineups (before kick-off,
//! each side's XI from its last game), what happened minute by minute, the match report and
//! commentary, and before a game the form, head-to-head, top players and the bookmakers'
//! chances. Fetched only when you open a match.

use serde_json::Value;

use crate::football::{self, api_path, get_from, parse_time, str_of, HOST};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub name: String,
    pub short: String,
    pub jersey: String,
    /// "G", "CD-L", "AM", "F"…
    pub pos: String,
    /// Where they line up in the formation: 1 is the keeper, then from the back (0: a sub).
    pub place: u32,
    pub starter: bool,
    /// Came on, went off.
    pub on: bool,
    pub off: bool,
    pub goals: u32,
    pub assists: u32,
    pub yellow: u32,
    pub red: u32,
    /// The position in words ("Opening batter", "Point guard") and the captain's mark.
    pub role: String,
    pub captain: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lineup {
    pub formation: String,
    pub players: Vec<Player>,
    /// From an earlier game ("vs BOU · Sun 13 Dec") when this one's isn't out yet.
    pub from: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Goal,
    Own,
    Pen,
    Yellow,
    Red,
    Sub,
    Whistle,
    Other,
    /// A score in another sport: a touchdown, a goal on the ice, a run.
    Score,
    /// A penalty (ice hockey's two minutes).
    Foul,
}

/// Something that happened: a goal, a card, a change, a whistle.
#[derive(Clone, Debug, PartialEq)]
pub struct Ev {
    pub minute: String,
    pub kind: Kind,
    /// The home side's (true), the away side's (false), or neither.
    pub home: Option<bool>,
    /// Who: the scorer, the player booked, "On for Off".
    pub who: String,
    pub text: String,
}

/// One stat, both sides: as written, and as numbers for the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub label: String,
    pub home: String,
    pub away: String,
    pub h: f32,
    pub a: f32,
    /// Fewer is better (fouls, turnovers).
    pub low: bool,
}

/// A table of players: a batting card, a box score, a side's passing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// "Canada batting", "Passing", "Forwards".
    pub title: String,
    pub home: Option<bool>,
    pub cols: Vec<String>,
    pub rows: Vec<TRow>,
    /// The side's totals, column by column (empty when there are none).
    pub total: Vec<String>,
    /// Under it: extras and the total, who didn't bat or play.
    pub foot: String,
    /// The rows carry a long note of their own (how a batter was out).
    pub notes: bool,
    /// What it belongs to, kept together and headed on its page ("1st innings · India
    /// 340/7 (50 ov)"); empty for none.
    pub group: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TRow {
    pub name: String,
    /// How they were out, or the position.
    pub sub: String,
    pub cells: Vec<String>,
    /// Not out, a starter, the best figures.
    pub strong: bool,
}

/// A cricket innings: whose, the score, the run rate, and the best with bat and ball.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Innings {
    pub home: Option<bool>,
    pub team: String,
    pub score: String,
    pub rate: String,
    pub bat: Vec<String>,
    pub bowl: Vec<String>,
}

/// A recent result: W, D or L, against whom, the score, home or away, when, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub res: char,
    pub opp: String,
    pub score: String,
    pub away: bool,
    pub start: i64,
    pub comp: String,
    pub id: String,
}

/// A past meeting: when, and "ARS 2–3 MAN".
#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    pub start: i64,
    pub line: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub id: String,
    /// The stats are the season's so far (before kick-off), not this match's.
    pub season: bool,
    pub stats: Vec<Stat>,
    /// Home, then away (empty when there are none).
    pub lineups: Vec<Lineup>,
    pub events: Vec<Ev>,
    pub headline: String,
    pub report: Vec<String>,
    /// Newest last: (minute, what happened).
    pub commentary: Vec<(String, String)>,
    /// Home's, then away's, oldest first.
    pub form: [Vec<Form>; 2],
    pub meetings: Vec<Meeting>,
    /// The bookmakers' chances: home, draw (0 where there are none), away; adding to 1.
    pub chance: Option<[f32; 3]>,
    /// (what, home's best, away's best): ("Goals", "Ødegaard · 5", "Mbeumo · 5").
    pub leaders: Vec<(String, String, String)>,
    pub venue: String,
    pub attendance: u32,
    pub referee: String,
    pub error: Option<String>,
    /// "soccer", "cricket", "basketball"…
    pub sport: String,
    /// The score by quarter, period or innings: the names, then each side's.
    pub periods: Vec<String>,
    pub lines: [Vec<String>; 2],
    /// Box scores, batting and bowling cards.
    pub tables: Vec<Table>,
    /// Cricket: each innings, in order.
    pub innings: Vec<Innings>,
    /// How it ended ("Nepal won by 5 wkts"), and the toss and the format.
    pub result: String,
    pub notes: Vec<String>,
    /// The best in the match, either side: (home?, "Bhurtel 91 (102)").
    pub best_bat: Vec<(Option<bool>, String)>,
    pub best_bowl: Vec<(Option<bool>, String)>,
}

/// Fetch a match's sheet (and, before its lineups are out, each side's last XI).
pub fn fetch(league: &str, id: &str) -> Sheet {
    let path = format!("/apis/site/v2/sports/{}/summary?event={id}", api_path(league));
    // ESPN's servers stumble now and then (a 502, a 503, no answer): try again, a little
    // later each time, before giving up.
    let mut tries = 0;
    let v = loop {
        match get_from(HOST, &path) {
            Ok(v) => break v,
            Err(e) if tries < 3 && passing(&e) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(700 * tries));
            }
            Err(e) => return Sheet { id: id.into(), error: Some(e), ..Sheet::default() },
        }
    };
    let mut s = parse(&v, id, football::sport_of(league));
    if s.lineups.is_empty() && s.sport == "soccer" {
        s.lineups = likely(&v, &s);
    }
    s
}

/// An error worth another try: the server's trouble (5xx) or the connection's, not a match
/// that isn't there (404).
fn passing(e: &str) -> bool {
    match e.strip_prefix("HTTP ") {
        Some(code) => code.starts_with('5') || code == "429",
        None => e != "unreadable response",
    }
}

/// The home and away teams' ids, from the header.
fn sides(v: &Value) -> (String, String) {
    let mut home = String::new();
    let mut away = String::new();
    for c in v["header"]["competitions"][0]["competitors"].as_array().into_iter().flatten() {
        let id = str_of(&c["team"]["id"]);
        if c["homeAway"] == "home" {
            home = id;
        } else {
            away = id;
        }
    }
    (home, away)
}

pub fn parse(v: &Value, id: &str, sport: &str) -> Sheet {
    let (home, away) = sides(v);
    let side_of = |team: &str| -> Option<bool> {
        if team.is_empty() {
            None
        } else if team == home {
            Some(true)
        } else if team == away {
            Some(false)
        } else {
            None
        }
    };
    let state = str_of(&v["header"]["competitions"][0]["status"]["type"]["state"]);
    let mut s = Sheet { id: id.into(), season: state == "pre", sport: sport.into(), ..Sheet::default() };

    // The team stats, home and away paired by name.
    let teams = v["boxscore"]["teams"].as_array().cloned().unwrap_or_default();
    let of = |want: &str| teams.iter().find(|t| str_of(&t["team"]["id"]) == want).map(|t| t["statistics"].as_array().cloned().unwrap_or_default()).unwrap_or_default();
    let (hs, as_) = (of(&home), of(&away));
    s.stats = pair_stats(&hs, &as_, sport);

    // The lineups.
    let mut ups: Vec<(bool, Lineup)> = Vec::new();
    for r in v["rosters"].as_array().into_iter().flatten() {
        let players = players_of(r);
        if players.is_empty() {
            continue;
        }
        let at_home = r["homeAway"] == "home" || str_of(&r["team"]["id"]) == home;
        ups.push((at_home, Lineup { formation: str_of(&r["formation"]), players, from: None }));
    }
    ups.sort_by_key(|(h, _)| !*h);
    if ups.len() == 2 {
        s.lineups = ups.into_iter().map(|(_, l)| l).collect();
    }

    // What happened.
    for e in v["keyEvents"].as_array().into_iter().flatten() {
        let ty = str_of(&e["type"]["type"]);
        let text = str_of(&e["text"]);
        // ESPN's kinds: "goal", "goal---header", "penalty---scored", "own-goal", "yellow-card",
        // "red-card", "substitution", "kickoff"… (by whole words: "scored" holds "red").
        let kind = if ty.contains("own-goal") || text.contains("Own Goal") {
            Kind::Own
        } else if (ty.starts_with("penalty") && ty.contains("scored")) || (ty.starts_with("goal") && text.contains("penalty")) {
            Kind::Pen
        } else if ty.starts_with("goal") {
            Kind::Goal
        } else if ty.contains("red-card") {
            Kind::Red
        } else if ty.contains("yellow-card") {
            Kind::Yellow
        } else if ty.contains("substitution") {
            Kind::Sub
        } else if ["kickoff", "halftime", "end-regular-time", "start-2nd-half", "full-time", "end", "start-extra-time", "end-extra-time"].contains(&ty.as_str()) {
            Kind::Whistle
        } else if ty.contains("delay") {
            continue;
        } else {
            Kind::Other
        };
        let names: Vec<String> = e["participants"].as_array().into_iter().flatten().map(|p| str_of(&p["athlete"]["displayName"])).filter(|n| !n.is_empty()).collect();
        let who = match (kind, names.as_slice()) {
            (Kind::Sub, [on, off, ..]) => format!("{on} on for {off}"),
            (_, [n, ..]) => n.clone(),
            _ => String::new(),
        };
        let minute = str_of(&e["clock"]["displayValue"]);
        let text = if text.is_empty() { str_of(&e["type"]["text"]) } else { text };
        if kind == Kind::Whistle && text.is_empty() {
            continue;
        }
        s.events.push(Ev { minute, kind, home: side_of(&str_of(&e["team"]["id"])), who, text });
    }

    // The report.
    let art = &v["article"];
    s.headline = str_of(&art["headline"]);
    s.report = paragraphs(&str_of(&art["story"]));
    if s.report.is_empty() {
        let d = str_of(&art["description"]);
        if !d.is_empty() {
            s.report.push(d);
        }
    }
    if s.report.is_empty() {
        // Before a game: the latest news about it.
        let arts: Vec<&Value> = v["news"]["articles"].as_array().into_iter().flatten().filter(|a| !str_of(&a["headline"]).is_empty()).take(4).collect();
        for (k, a) in arts.iter().enumerate() {
            let (h, d) = (str_of(&a["headline"]), str_of(&a["description"]));
            if k == 0 {
                s.headline = h;
                if !d.is_empty() {
                    s.report.push(d);
                }
            } else {
                s.report.push(if d.is_empty() { h } else { format!("{h}. {d}") });
            }
        }
    }
    s.commentary = v["commentary"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| (str_of(&c["time"]["displayValue"]), str_of(&c["text"])))
        .filter(|(_, t)| !t.is_empty())
        .collect();

    // Form: each side's last five.
    for g in v["lastFiveGames"].as_array().into_iter().flatten() {
        let k = match side_of(&str_of(&g["team"]["id"])) {
            Some(true) => 0,
            Some(false) => 1,
            None => continue,
        };
        let mut f: Vec<Form> = g["events"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| Form {
                res: str_of(&e["gameResult"]).chars().next().unwrap_or('?'),
                opp: str_of(&e["opponent"]["abbreviation"]),
                score: str_of(&e["score"]),
                away: e["atVs"] == "@",
                start: parse_time(&str_of(&e["gameDate"])).unwrap_or(0),
                comp: str_of(&e["leagueAbbreviation"]),
                id: str_of(&e["id"]),
            })
            .collect();
        f.sort_by_key(|x| x.start);
        s.form[k] = f;
    }

    // Head to head.
    for e in v["seasonseries"].as_array().into_iter().flatten().flat_map(|x| x["events"].as_array().cloned().unwrap_or_default()) {
        let cs = e["competitors"].as_array().cloned().unwrap_or_default();
        let get = |ha: &str| cs.iter().find(|c| c["homeAway"] == ha).map(|c| (str_of(&c["team"]["abbreviation"]), str_of(&c["score"])));
        if let (Some((ha, hsc)), Some((aa, asc))) = (get("home"), get("away")) {
            if hsc.is_empty() {
                continue;
            }
            s.meetings.push(Meeting { start: parse_time(&str_of(&e["date"])).unwrap_or(0), line: format!("{ha} {hsc}–{asc} {aa}") });
        }
    }
    s.meetings.sort_by_key(|m| std::cmp::Reverse(m.start));
    s.meetings.dedup();
    s.meetings.truncate(5);

    // The bookmakers' chances (before kick-off).
    if s.season {
        let o = if v["pickcenter"][0].is_object() { &v["pickcenter"][0] } else { &v["odds"][0] };
        let ml = |x: &Value| x.as_f64().or_else(|| str_of(x).trim_start_matches('+').parse().ok());
        let p = |m: f64| if m < 0.0 { -m / (-m + 100.0) } else { 100.0 / (m + 100.0) };
        if let (Some(h), Some(a)) = (ml(&o["homeTeamOdds"]["moneyLine"]), ml(&o["awayTeamOdds"]["moneyLine"])) {
            let d = ml(&o["drawOdds"]["moneyLine"]).map(p).unwrap_or(0.0);
            let (h, a) = (p(h), p(a));
            let sum = h + d + a;
            if sum > 0.0 {
                s.chance = Some([(h / sum) as f32, (d / sum) as f32, (a / sum) as f32]);
            }
        }
    }

    // Each side's best at this and that.
    let mut lead: Vec<(String, String, String)> = Vec::new();
    for t in v["leaders"].as_array().into_iter().flatten() {
        let Some(h) = side_of(&str_of(&t["team"]["id"])) else { continue };
        for c in t["leaders"].as_array().into_iter().flatten() {
            let cat = str_of(&c["displayName"]);
            let Some(top) = c["leaders"].as_array().and_then(|l| l.first()) else { continue };
            let name = if sport == "cricket" { String::new() } else { str_of(&top["athlete"]["shortName"]) };
            let name = if name.is_empty() { str_of(&top["athlete"]["displayName"]) } else { name };
            let val = str_of(&top["displayValue"]);
            // "Matches: 15, Goals: 5" → "5".
            let val = val.rsplit(": ").next().unwrap_or(&val).to_string();
            let line = format!("{name} · {val}");
            match lead.iter_mut().find(|x| x.0 == cat) {
                Some(x) => {
                    if h {
                        x.1 = line
                    } else {
                        x.2 = line
                    }
                }
                None => lead.push(if h { (cat, line, String::new()) } else { (cat, String::new(), line) }),
            }
        }
    }
    s.leaders = lead;

    let gi = &v["gameInfo"];
    let city = str_of(&gi["venue"]["address"]["city"]);
    s.venue = str_of(&gi["venue"]["fullName"]);
    if !city.is_empty() && !s.venue.is_empty() {
        s.venue = format!("{} · {city}", s.venue);
    }
    s.attendance = gi["attendance"].as_u64().unwrap_or(0) as u32;
    s.referee = gi["officials"].as_array().and_then(|o| o.first()).map(|o| str_of(&o["displayName"])).unwrap_or_default();

    if sport == "cricket" {
        cricket(v, &mut s, &home);
    } else if sport != "soccer" {
        others(v, &mut s, &home, &away);
    }
    s
}

/// The players of one roster: the XI first (by place), then the bench.
fn players_of(r: &Value) -> Vec<Player> {
    let mut out: Vec<Player> = r["roster"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let stat = |k: &str| p["stats"].as_array().into_iter().flatten().find(|s| s["abbreviation"] == k).and_then(|s| s["value"].as_f64()).unwrap_or(0.0) as u32;
            let truthy = |x: &Value| x.as_bool().unwrap_or(x.is_object());
            Player {
                name: str_of(&p["athlete"]["displayName"]),
                short: str_of(&p["athlete"]["shortName"]),
                jersey: str_of(&p["jersey"]),
                pos: str_of(&p["position"]["abbreviation"]),
                place: str_of(&p["formationPlace"]).parse().unwrap_or(0),
                starter: p["starter"].as_bool().unwrap_or(false),
                on: truthy(&p["subbedIn"]),
                off: truthy(&p["subbedOut"]),
                goals: stat("G"),
                assists: stat("A"),
                yellow: stat("YC"),
                red: stat("RC"),
                role: str_of(&p["position"]["name"]),
                captain: p["captain"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    out.sort_by_key(|p| (!p.starter, if p.starter { p.place } else { 0 }));
    out
}

/// Before the lineups are out: each side's XI from its last game.
fn likely(v: &Value, s: &Sheet) -> Vec<Lineup> {
    let (home, away) = sides(v);
    let mut out = Vec::new();
    for (k, team) in [home, away].into_iter().enumerate() {
        let Some(last) = s.form[k].last() else { return Vec::new() };
        let Ok(g) = get_from(HOST, &format!("/apis/site/v2/sports/soccer/all/summary?event={}", last.id)) else { return Vec::new() };
        let Some(r) = g["rosters"].as_array().and_then(|rs| rs.iter().find(|r| str_of(&r["team"]["id"]) == team)) else { return Vec::new() };
        let mut players = players_of(r);
        // What they did in that game isn't this one's.
        for p in &mut players {
            (p.on, p.off, p.goals, p.assists, p.yellow, p.red) = (false, false, 0, 0, 0, 0);
        }
        if !players.iter().any(|p| p.starter) {
            return Vec::new();
        }
        let from = format!("{} {} · {}", if last.away { "at" } else { "vs" }, last.opp, football::day(last.start));
        out.push(Lineup { formation: str_of(&r["formation"]), players, from: Some(from) });
    }
    out
}

/// Football's stats worth showing, in this order, and what to call them.
const SOCCER: [(&str, &str); 17] = [
    ("possessionPct", "Possession"),
    ("totalShots", "Shots"),
    ("shotsOnTarget", "On target"),
    ("blockedShots", "Blocked shots"),
    ("wonCorners", "Corners"),
    ("offsides", "Offsides"),
    ("foulsCommitted", "Fouls"),
    ("yellowCards", "Yellow cards"),
    ("redCards", "Red cards"),
    ("saves", "Saves"),
    ("totalPasses", "Passes"),
    ("passPct", "Pass accuracy"),
    ("totalCrosses", "Crosses"),
    ("totalLongBalls", "Long balls"),
    ("totalTackles", "Tackles"),
    ("interceptions", "Interceptions"),
    ("totalClearance", "Clearances"),
];

/// Before kick-off: the season's so far.
const SEASON: [(&str, &str); 4] = [("totalGoals", "Goals scored"), ("goalsConceded", "Goals conceded"), ("goalDifference", "Goal difference"), ("goalAssists", "Assists")];

/// Basketball's team stats worth showing.
const BASKETBALL: [(&str, &str); 16] = [
    ("fieldGoalsMade-fieldGoalsAttempted", "Field goals"),
    ("fieldGoalPct", "Field goal %"),
    ("threePointFieldGoalsMade-threePointFieldGoalsAttempted", "Three-pointers"),
    ("threePointFieldGoalPct", "Three-point %"),
    ("freeThrowsMade-freeThrowsAttempted", "Free throws"),
    ("freeThrowPct", "Free throw %"),
    ("totalRebounds", "Rebounds"),
    ("offensiveRebounds", "Offensive rebounds"),
    ("defensiveRebounds", "Defensive rebounds"),
    ("assists", "Assists"),
    ("steals", "Steals"),
    ("blocks", "Blocks"),
    ("totalTurnovers", "Turnovers"),
    ("fastBreakPoints", "Fast-break points"),
    ("pointsInPaint", "Points in the paint"),
    ("fouls", "Fouls"),
];

/// American football's.
const GRIDIRON: [(&str, &str); 18] = [
    ("totalYards", "Total yards"),
    ("netPassingYards", "Passing yards"),
    ("rushingYards", "Rushing yards"),
    ("firstDowns", "First downs"),
    ("thirdDownEff", "Third downs"),
    ("fourthDownEff", "Fourth downs"),
    ("completionAttempts", "Completions"),
    ("yardsPerPass", "Yards per pass"),
    ("yardsPerRushAttempt", "Yards per rush"),
    ("yardsPerPlay", "Yards per play"),
    ("totalOffensivePlays", "Plays"),
    ("redZoneAttempts", "Red zone (scored)"),
    ("sacksYardsLost", "Sacked (yards)"),
    ("turnovers", "Turnovers"),
    ("interceptions", "Interceptions thrown"),
    ("fumblesLost", "Fumbles lost"),
    ("totalPenaltiesYards", "Penalties (yards)"),
    ("possessionTime", "Possession"),
];

/// Ice hockey's.
const HOCKEY: [(&str, &str); 13] = [
    ("shotsTotal", "Shots"),
    ("hits", "Hits"),
    ("blockedShots", "Blocked shots"),
    ("faceoffsWon", "Faceoffs won"),
    ("faceoffPercent", "Faceoff %"),
    ("powerPlayGoals", "Power-play goals"),
    ("powerPlayOpportunities", "Power plays"),
    ("powerPlayPct", "Power-play %"),
    ("shortHandedGoals", "Short-handed goals"),
    ("takeaways", "Takeaways"),
    ("giveaways", "Giveaways"),
    ("penalties", "Penalties"),
    ("penaltyMinutes", "Penalty minutes"),
];

/// Stats where fewer is better.
const LOW: [&str; 14] = [
    "foulsCommitted",
    "yellowCards",
    "redCards",
    "offsides",
    "totalTurnovers",
    "turnovers",
    "fouls",
    "interceptions",
    "fumblesLost",
    "totalPenaltiesYards",
    "sacksYardsLost",
    "giveaways",
    "penalties",
    "penaltyMinutes",
];

fn pair_stats(hs: &[Value], as_: &[Value], sport: &str) -> Vec<Stat> {
    let find = |list: &[Value], name: &str| list.iter().find(|s| s["name"] == name).cloned();
    let known: Vec<(&str, &str)> = match sport {
        "basketball" => BASKETBALL.to_vec(),
        "football" => GRIDIRON.to_vec(),
        "hockey" => HOCKEY.to_vec(),
        _ => SOCCER.iter().chain(SEASON.iter()).copied().collect(),
    };
    let names: Vec<(String, String)> = if hs.iter().any(|s| known.iter().any(|(n, _)| s["name"] == *n)) {
        known.iter().filter(|(n, _)| find(hs, n).is_some()).map(|(n, l)| (n.to_string(), l.to_string())).collect()
    } else {
        // Another sport: every stat, as ESPN calls it.
        hs.iter()
            .map(|s| {
                let label = [&s["label"], &s["displayName"], &s["shortDisplayName"]].iter().map(|x| str_of(x)).find(|x| !x.is_empty()).unwrap_or_else(|| str_of(&s["name"]));
                (str_of(&s["name"]), label)
            })
            .filter(|(n, _)| !n.is_empty())
            .collect()
    };
    let mut out = Vec::new();
    for (name, label) in names {
        let (Some(h), Some(a)) = (find(hs, &name), find(as_, &name)) else { continue };
        let (hv, av) = (str_of(&h["displayValue"]), str_of(&a["displayValue"]));
        if hv.is_empty() && av.is_empty() {
            continue;
        }
        let curated = known.iter().any(|(n, _)| *n == name);
        if !curated && hv.trim_matches(['0', '.', '-', '%']).is_empty() && av.trim_matches(['0', '.', '-', '%']).is_empty() {
            // Nothing either side, in a list of everything.
            continue;
        }
        let (mut hn, mut an) = (stat_num(&hv), stat_num(&av));
        // Shares: 0.8 shown as 80%, 46 as 46%.
        let share = name.ends_with("Pct") || name.ends_with("Percent") || name.ends_with("Percentage");
        let (hv, av) = if share && hn <= 1.0 && an <= 1.0 && name != "possessionPct" && (hv.contains('.') || av.contains('.')) && !(hn == 0.0 && an == 0.0) {
            hn *= 100.0;
            an *= 100.0;
            (format!("{hn:.0}%"), format!("{an:.0}%"))
        } else if share {
            let p = |x: String| if x.ends_with('%') { x } else { format!("{x}%") };
            (p(hv), p(av))
        } else {
            (hv, av)
        };
        out.push(Stat { label, home: hv, away: av, h: hn, a: an, low: LOW.contains(&name.as_str()) });
    }
    out
}

/// A stat as a number for its bar: "38-82" → 38, "19/34" → 19, "25:28" → 25.47.
fn stat_num(s: &str) -> f32 {
    let s = s.trim().trim_end_matches('%');
    if let Some((m, sec)) = s.split_once(':') {
        return m.parse::<f32>().unwrap_or(0.0) + sec.parse::<f32>().unwrap_or(0.0) / 60.0;
    }
    s.split(['-', '/']).next().and_then(|x| x.trim().parse().ok()).unwrap_or(0.0)
}

/// A period's name: "Q2", "OT", "3rd", "7".
fn period_name(sport: &str, n: usize) -> String {
    match sport {
        "basketball" | "football" | "australian-football" => match n {
            1..=4 => format!("Q{n}"),
            5 => "OT".into(),
            _ => format!("{}OT", n - 4),
        },
        "hockey" => match n {
            1 => "1st".into(),
            2 => "2nd".into(),
            3 => "3rd".into(),
            4 => "OT".into(),
            _ => "SO".into(),
        },
        "rugby" | "rugby-league" => match n {
            1 => "1st".into(),
            2 => "2nd".into(),
            _ => "ET".into(),
        },
        _ => n.to_string(),
    }
}

/// The sports other than football and cricket: the score by period, the players' tables,
/// the scoring plays, and the plays as commentary.
fn others(v: &Value, s: &mut Sheet, home: &str, away: &str) {
    let sport = s.sport.clone();
    let side_of = |team: &str| -> Option<bool> {
        if team.is_empty() {
            None
        } else if team == home {
            Some(true)
        } else if team == away {
            Some(false)
        } else {
            None
        }
    };
    // The score by period.
    for c in v["header"]["competitions"][0]["competitors"].as_array().into_iter().flatten() {
        let k = if c["homeAway"] == "home" { 0 } else { 1 };
        s.lines[k] = c["linescores"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                let d = str_of(&l["displayValue"]);
                if d.is_empty() {
                    str_of(&l["value"])
                } else {
                    d
                }
            })
            .collect();
    }
    let n = s.lines[0].len().max(s.lines[1].len());
    s.periods = (1..=n).map(|i| period_name(&sport, i)).collect();

    // Each side's players, group by group: home then away, so they pair up.
    let mut groups: Vec<(String, bool, Table)> = Vec::new();
    for t in v["boxscore"]["players"].as_array().into_iter().flatten() {
        let Some(h) = side_of(&str_of(&t["team"]["id"])) else { continue };
        for g in t["statistics"].as_array().into_iter().flatten() {
            let gname = str_of(&g["name"]);
            if let Some(tb) = player_table(&sport, &gname, g, h) {
                groups.push((gname, h, tb));
            }
        }
    }
    let mut order: Vec<String> = Vec::new();
    for (g, _, _) in &groups {
        if !order.contains(g) {
            order.push(g.clone());
        }
    }
    for g in order {
        for h in [true, false] {
            if let Some((_, _, t)) = groups.iter().find(|(n, side, _)| *n == g && *side == h) {
                s.tables.push(t.clone());
            }
        }
    }

    // The scores as they came (and ice hockey's penalties).
    if s.events.is_empty() {
        let plays: Vec<Value> = match v["scoringPlays"].as_array() {
            Some(p) if !p.is_empty() => p.clone(),
            // Basketball scores too often for a list of them.
            _ if sport == "basketball" => Vec::new(),
            _ => v["plays"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["scoringPlay"].as_bool().unwrap_or(false) || str_of(&p["type"]["text"]).contains("Penalty"))
                .cloned()
                .collect(),
        };
        for p in plays {
            let kind_name = str_of(&p["type"]["text"]);
            let scoring = p["scoringPlay"].as_bool().unwrap_or(true) && !kind_name.contains("Penalty");
            let per = p["period"]["number"].as_u64().unwrap_or(0) as usize;
            let clock = str_of(&p["clock"]["displayValue"]);
            let minute = if per > 0 { format!("{} {clock}", period_name(&sport, per)).trim().to_string() } else { clock };
            let text = str_of(&p["text"]);
            let names: Vec<String> = p["participants"].as_array().into_iter().flatten().map(|x| str_of(&x["athlete"]["displayName"])).filter(|n| !n.is_empty()).collect();
            let who = if sport == "football" { kind_name.clone() } else { names.first().cloned().unwrap_or(kind_name) };
            let score = match (p["homeScore"].as_u64(), p["awayScore"].as_u64()) {
                (Some(h), Some(a)) if scoring => format!("  ·  {h}–{a}"),
                _ => String::new(),
            };
            s.events.push(Ev { minute, kind: if scoring { Kind::Score } else { Kind::Foul }, home: side_of(&str_of(&p["team"]["id"])), who, text: format!("{text}{score}") });
        }
    }
    // Every play, as commentary.
    if s.commentary.is_empty() {
        s.commentary = v["plays"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                let per = p["period"]["number"].as_u64().unwrap_or(0) as usize;
                let at = format!("{} {}", if per > 0 { period_name(&sport, per) } else { String::new() }, str_of(&p["clock"]["displayValue"]));
                (at.trim().to_string(), str_of(&p["text"]))
            })
            .filter(|(_, t)| !t.is_empty())
            .collect();
    }
}

/// The columns worth showing of a group of players' stats, by ESPN's keys ("*": the first
/// few, whatever they are).
fn wanted(sport: &str, group: &str) -> &'static [&'static str] {
    match (sport, group) {
        ("basketball", _) => &[
            "minutes",
            "points",
            "rebounds",
            "assists",
            "fieldGoalsMade-fieldGoalsAttempted",
            "threePointFieldGoalsMade-threePointFieldGoalsAttempted",
            "freeThrowsMade-freeThrowsAttempted",
            "steals",
            "blocks",
            "turnovers",
            "plusMinus",
        ],
        ("football", "passing") => &["completions/passingAttempts", "passingYards", "yardsPerPassAttempt", "passingTouchdowns", "interceptions", "sacks-sackYardsLost", "QBRating"],
        ("football", "rushing") => &["rushingAttempts", "rushingYards", "yardsPerRushAttempt", "rushingTouchdowns", "longRushing"],
        ("football", "receiving") => &["receptions", "receivingYards", "yardsPerReception", "receivingTouchdowns", "longReception", "receivingTargets"],
        ("football", "defensive") => &["totalTackles", "soloTackles", "sacks", "tacklesForLoss", "passesDefended", "QBHits"],
        ("football", "interceptions") => &["interceptions", "interceptionYards", "interceptionTouchdowns"],
        ("football", "kicking") => &["fieldGoalsMade/fieldGoalAttempts", "fieldGoalPct", "longFieldGoalMade", "extraPointsMade/extraPointAttempts", "totalKickingPoints"],
        ("football", "punting") => &["punts", "puntYards", "grossAvgPuntYards", "puntsInside20", "longPunt"],
        ("football", _) => &[],
        ("hockey", "goalies") => &["shotsAgainst", "goalsAgainst", "saves", "savePct", "timeOnIce"],
        ("hockey", _) => &["goals", "assists", "plusMinus", "shotsTotal", "hits", "blockedShots", "timeOnIce", "penaltyMinutes"],
        _ => &["*"],
    }
}

/// A side's group of players as a table, its columns chosen for the sport.
fn player_table(sport: &str, group: &str, g: &Value, home: bool) -> Option<Table> {
    let keys: Vec<String> = g["keys"].as_array().into_iter().flatten().map(str_of).collect();
    let labels: Vec<String> = g["labels"].as_array().into_iter().flatten().map(str_of).collect();
    let want = wanted(sport, group);
    if want.is_empty() {
        return None;
    }
    let idx: Vec<usize> = if want == ["*"] { (0..labels.len().min(8)).collect() } else { want.iter().filter_map(|w| keys.iter().position(|k| k == w)).collect() };
    if idx.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    let mut idle = Vec::new();
    for a in g["athletes"].as_array().into_iter().flatten() {
        let stats: Vec<String> = a["stats"].as_array().into_iter().flatten().map(str_of).collect();
        let full = str_of(&a["athlete"]["displayName"]);
        let mut name = str_of(&a["athlete"]["shortName"]);
        if name.is_empty() {
            // "Patrick Mahomes" → "P. Mahomes".
            name = match full.split_once(' ') {
                Some((f, l)) => format!("{}. {l}", f.chars().next().unwrap_or(' ')),
                None => full.clone(),
            };
        }
        if stats.is_empty() || a["didNotPlay"].as_bool().unwrap_or(false) {
            idle.push(name);
            continue;
        }
        rows.push(TRow {
            name,
            sub: str_of(&a["athlete"]["position"]["abbreviation"]),
            cells: idx.iter().map(|&i| stats.get(i).cloned().unwrap_or_default()).collect(),
            strong: a["starter"].as_bool().unwrap_or(false),
        });
    }
    if rows.is_empty() {
        return None;
    }
    let totals: Vec<String> = g["totals"].as_array().into_iter().flatten().map(str_of).collect();
    let title = match group {
        "" => "Players".to_string(),
        "defensive" | "defenses" => "Defence".to_string(),
        g => {
            let mut c = g.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    };
    Some(Table {
        title,
        home: Some(home),
        cols: idx.iter().map(|&i| labels.get(i).cloned().unwrap_or_default()).collect(),
        rows,
        total: if totals.iter().all(|t| t.is_empty()) { Vec::new() } else { idx.iter().map(|&i| totals.get(i).cloned().unwrap_or_default()).collect() },
        foot: if idle.is_empty() { String::new() } else { format!("Didn't play: {}", idle.join(", ")) },
        notes: false,
        group: String::new(),
    })
}

type Figures = std::collections::HashMap<String, String>;

/// A player's figures for each innings in a period, by name ("runs" → "40"), and how they
/// were out.
fn innings_stats(per: &Value) -> Vec<(Figures, String)> {
    per["linescores"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|ls| {
            let st = &ls["statistics"];
            let map = st["categories"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|c| c["stats"].as_array().cloned().unwrap_or_default())
                .map(|x| (str_of(&x["name"]), str_of(&x["displayValue"])))
                .collect();
            (map, unescape(&str_of(&st["batting"]["outDetails"]["shortText"])))
        })
        .collect()
}

/// One batter's innings: (period, home side's?, where they batted, the row, runs).
struct Bat {
    period: u64,
    home: bool,
    order: u32,
    row: TRow,
    runs: u32,
}

/// One bowler's spell: (period, home side's?, when they came on, the row, wickets, runs).
struct Bowl {
    period: u64,
    home: bool,
    order: u32,
    row: TRow,
    wickets: u32,
    runs: u32,
}

/// An innings from the header.
struct Inn {
    period: u64,
    home: bool,
    team: String,
    abbr: String,
    runs: u64,
    wickets: u64,
    overs: f64,
    note: String,
}

/// Balls in "44.4" overs.
fn balls_in(overs: f64) -> f64 {
    overs.trunc() * 6.0 + (overs.fract() * 10.0).round()
}

/// Cricket: each innings from the header, then the batting and bowling cards from each
/// player's own figures (ESPN's ready-made cards can lag behind), the toss and the result.
/// "1st", "2nd", "3rd", "4th".
fn nth(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

fn cricket(v: &Value, s: &mut Sheet, home: &str) {
    let comp = &v["header"]["competitions"][0];
    s.result = str_of(&comp["status"]["summary"]);
    if s.season {
        cricket_before(v, s, home);
    }
    for n in v["notes"].as_array().into_iter().flatten() {
        let (ty, text) = (str_of(&n["type"]), str_of(&n["text"]));
        match ty.as_str() {
            "toss" => s.notes.push(format!("Toss: {}", text.replace(" ,", ","))),
            "matchdays" => s.notes.push(text),
            "hoursofplay" => s.notes.push(format!("Hours: {text}")),
            "playerofthematch" | "pom" | "potm" | "mom" => s.notes.push(format!("Player of the match: {text}")),
            "matchnote" => {
                let whistle = text.ends_with("Innings") || text.starts_with("Innings Break") || text.starts_with("Innings Closed");
                s.events.push(Ev { minute: String::new(), kind: if whistle { Kind::Whistle } else { Kind::Other }, home: None, who: String::new(), text });
            }
            _ => {}
        }
    }

    // The innings, in order.
    let mut inns: Vec<Inn> = Vec::new();
    for c in comp["competitors"].as_array().into_iter().flatten() {
        let h = str_of(&c["team"]["id"]) == home;
        for l in c["linescores"].as_array().into_iter().flatten() {
            let runs = l["runs"].as_u64().unwrap_or(0);
            if !l["isBatting"].as_bool().unwrap_or(false) && runs == 0 {
                continue;
            }
            inns.push(Inn {
                period: l["period"].as_u64().unwrap_or(0),
                home: h,
                team: str_of(&c["team"]["displayName"]),
                abbr: str_of(&c["team"]["abbreviation"]),
                runs,
                wickets: l["wickets"].as_u64().unwrap_or(0),
                overs: l["overs"].as_f64().unwrap_or(0.0),
                note: str_of(&l["description"]),
            });
        }
    }
    inns.sort_by_key(|x| x.period);

    // Every player's figures, innings by innings.
    let mut bat: Vec<Bat> = Vec::new();
    let mut bowl: Vec<Bowl> = Vec::new();
    let mut idle: Vec<(u64, bool, String)> = Vec::new();
    let mut xi: Vec<Vec<Player>> = vec![Vec::new(), Vec::new()];
    let (mut fours, mut sixes) = ([0u32; 2], [0u32; 2]);
    for r in v["rosters"].as_array().into_iter().flatten() {
        let h = str_of(&r["team"]["id"]) == home;
        let k = if h { 0 } else { 1 };
        xi[k] = players_of(r);
        for p in r["roster"].as_array().into_iter().flatten() {
            let name = str_of(&p["athlete"]["displayName"]);
            let short = {
                let b = str_of(&p["athlete"]["battingName"]);
                if b.is_empty() {
                    name.clone()
                } else {
                    b
                }
            };
            for per in p["linescores"].as_array().into_iter().flatten() {
                let period = per["period"].as_u64().unwrap_or(0);
                for (st, out) in innings_stats(per) {
                    let g = |k: &str| st.get(k).cloned().unwrap_or_default();
                    let n = |k: &str| g(k).parse::<u32>().unwrap_or(0);
                    if n("batted") == 1 {
                        let not_out = n("outs") == 0;
                        let how = if !out.is_empty() {
                            out.clone()
                        } else if not_out {
                            "not out".into()
                        } else {
                            g("dismissalCard")
                        };
                        let (runs, balls) = (n("runs"), n("ballsFaced"));
                        let sr = if balls > 0 { format!("{:.1}", runs as f32 * 100.0 / balls as f32) } else { "-".into() };
                        fours[k] += n("fours");
                        sixes[k] += n("sixes");
                        let row = TRow { name: short.clone(), sub: how, cells: vec![runs.to_string(), balls.to_string(), n("fours").to_string(), n("sixes").to_string(), sr], strong: not_out };
                        bat.push(Bat { period, home: h, order: n("battingPosition"), row, runs });
                    } else if n("bowled") == 1 {
                        let (w, c) = (n("wickets"), n("conceded"));
                        let mut extra = Vec::new();
                        if n("wides") > 0 {
                            extra.push(format!("{}w", n("wides")));
                        }
                        if n("noballs") > 0 {
                            extra.push(format!("{}nb", n("noballs")));
                        }
                        let row = TRow { name: short.clone(), sub: extra.join(" "), cells: vec![g("overs"), n("maidens").to_string(), c.to_string(), w.to_string(), g("economyRate")], strong: false };
                        bowl.push(Bowl { period, home: h, order: n("bowlingPosition"), row, wickets: w, runs: c });
                    } else if !st.is_empty() && inns.iter().any(|i| i.period == period && i.home == h) {
                        idle.push((period, h, short.clone()));
                    }
                }
            }
        }
    }
    if xi.iter().all(|x| !x.is_empty()) {
        s.lineups = xi.into_iter().map(|players| Lineup { formation: String::new(), players, from: None }).collect();
    }

    let bat_line = |b: &Bat| format!("{} {}{} ({})", b.row.name, b.runs, if b.row.strong { "*" } else { "" }, b.row.cells[1]);
    let bowl_line = |b: &Bowl| format!("{} {}/{}", b.row.name, b.wickets, b.runs);
    for (at, inn) in inns.iter().enumerate() {
        let score = if inn.wickets >= 10 { inn.runs.to_string() } else { format!("{}/{}", inn.runs, inn.wickets) };
        let balls = balls_in(inn.overs);
        let rate = if balls > 0.0 { format!("RR {:.2}", inn.runs as f64 * 6.0 / balls) } else { String::new() };
        let ov = if inn.overs.fract() == 0.0 { format!("{:.0} ov", inn.overs) } else { format!("{:.1} ov", inn.overs) };
        // "all out", and a declaration or follow-on ("complete" and "target reached" say
        // nothing the score doesn't).
        let tail = match inn.note.as_str() {
            _ if inn.wickets >= 10 => " all out".to_string(),
            d if d.contains("dec") || d.contains("follow") || d.contains("f/o") => format!(" {d}"),
            _ => String::new(),
        };
        // The batting card.
        let mut rows: Vec<&Bat> = bat.iter().filter(|b| b.period == inn.period && b.home == inn.home).collect();
        rows.sort_by_key(|b| b.order);
        let batted: u32 = rows.iter().map(|b| b.runs).sum();
        let extras = (inn.runs as u32).saturating_sub(batted);
        let dnb: Vec<String> = idle.iter().filter(|x| x.0 == inn.period && x.1 == inn.home).map(|x| x.2.clone()).collect();
        let mut foot = format!("Extras {extras}  ·  Total {score}{tail} ({ov})");
        if !dnb.is_empty() {
            foot.push_str(&format!("  ·  Did not bat: {}", dnb.join(", ")));
        }
        // The innings heads its batting card and the bowling against it, on one page.
        let group = format!("{} innings · {} {score}{tail} ({ov})", nth(at + 1), inn.team);
        if !rows.is_empty() {
            s.tables.push(Table {
                group: group.clone(),
                title: format!("{} batting", inn.team),
                home: Some(inn.home),
                cols: ["R", "B", "4s", "6s", "SR"].map(String::from).to_vec(),
                rows: rows.iter().map(|b| b.row.clone()).collect(),
                total: Vec::new(),
                foot,
                notes: true,
            });
        }
        // The other side's bowling.
        let mut brows: Vec<&Bowl> = bowl.iter().filter(|b| b.period == inn.period && b.home != inn.home).collect();
        brows.sort_by_key(|b| b.order);
        let top = brows.iter().map(|b| (b.wickets, std::cmp::Reverse(b.runs))).max();
        if !brows.is_empty() {
            let other = inns.iter().find(|x| x.home != inn.home).map(|x| x.team.clone()).unwrap_or_default();
            s.tables.push(Table {
                group: group.clone(),
                title: format!("{other} bowling"),
                home: Some(!inn.home),
                cols: ["O", "M", "R", "W", "Econ"].map(String::from).to_vec(),
                rows: brows.iter().map(|b| TRow { strong: b.wickets > 0 && Some((b.wickets, std::cmp::Reverse(b.runs))) == top, ..b.row.clone() }).collect(),
                total: Vec::new(),
                foot: String::new(),
                notes: false,
            });
        }
        let mut best: Vec<&Bat> = rows.clone();
        best.sort_by_key(|b| std::cmp::Reverse(b.runs));
        let mut bb: Vec<&Bowl> = brows.clone();
        bb.sort_by_key(|b| (std::cmp::Reverse(b.wickets), b.runs));
        s.innings.push(Innings {
            home: Some(inn.home),
            team: if inn.team.chars().count() > 14 { inn.abbr.clone() } else { inn.team.clone() },
            score: format!("{score}{tail} ({ov})"),
            rate,
            bat: best.iter().take(2).map(|b| bat_line(b)).collect(),
            bowl: bb.iter().filter(|b| b.wickets > 0).take(2).map(|b| bowl_line(b)).collect(),
        });
    }

    // The match's best, either side.
    let mut all_bat: Vec<&Bat> = bat.iter().filter(|b| b.runs > 0).collect();
    all_bat.sort_by_key(|b| std::cmp::Reverse(b.runs));
    s.best_bat = all_bat.iter().take(3).map(|b| (Some(b.home), bat_line(b))).collect();
    let mut all_bowl: Vec<&Bowl> = bowl.iter().filter(|b| b.wickets > 0).collect();
    all_bowl.sort_by_key(|b| (std::cmp::Reverse(b.wickets), b.runs));
    s.best_bowl = all_bowl.iter().take(3).map(|b| (Some(b.home), bowl_line(b))).collect();

    // Side by side: the runs, the rate, the boundaries, the extras, the wickets taken.
    if inns.is_empty() {
        return;
    }
    let mut runs = [0u64; 2];
    let mut balls = [0f64; 2];
    let mut taken = [0u64; 2];
    for inn in &inns {
        let k = if inn.home { 0 } else { 1 };
        runs[k] += inn.runs;
        balls[k] += balls_in(inn.overs);
        taken[1 - k] += inn.wickets;
    }
    let mk = |label: &str, h: String, a: String| Stat { h: stat_num(&h), a: stat_num(&a), label: label.into(), home: h, away: a, low: false };
    let rr = |k: usize| if balls[k] > 0.0 { format!("{:.2}", runs[k] as f64 * 6.0 / balls[k]) } else { "-".into() };
    let ov = |k: usize| {
        let b = balls[k] as u64;
        if b % 6 == 0 {
            format!("{}", b / 6)
        } else {
            format!("{}.{}", b / 6, b % 6)
        }
    };
    let extras = |h: bool| -> u32 {
        let total: u64 = inns.iter().filter(|x| x.home == h).map(|x| x.runs).sum();
        let batted: u32 = bat.iter().filter(|b| b.home == h).map(|b| b.runs).sum();
        (total as u32).saturating_sub(batted)
    };
    s.stats = vec![
        mk("Runs", runs[0].to_string(), runs[1].to_string()),
        mk("Overs faced", ov(0), ov(1)),
        mk("Run rate", rr(0), rr(1)),
        mk("Wickets taken", taken[0].to_string(), taken[1].to_string()),
        mk("Fours", fours[0].to_string(), fours[1].to_string()),
        mk("Sixes", sixes[0].to_string(), sixes[1].to_string()),
        mk("Extras received", extras(true).to_string(), extras(false).to_string()),
    ];
}

/// Cricket before a game: each side's squad, their past meetings and how the series stands.
fn cricket_before(v: &Value, s: &mut Sheet, home: &str) {
    let mut squads: Vec<(bool, Lineup)> = Vec::new();
    for sq in v["squads"].as_array().into_iter().flatten() {
        let h = str_of(&sq["team"]["id"]) == home;
        let players: Vec<Player> = sq["athletes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| Player {
                name: str_of(&a["displayName"]),
                role: str_of(&a["position"]["name"]),
                pos: if a["keeper"].as_bool().unwrap_or(false) { "WK".into() } else { str_of(&a["position"]["abbreviation"]) },
                captain: a["captain"].as_bool().unwrap_or(false),
                starter: true,
                ..Player::default()
            })
            .collect();
        if !players.is_empty() {
            squads.push((h, Lineup { formation: String::new(), players, from: Some("squad".into()) }));
        }
    }
    squads.sort_by_key(|(h, _)| !*h);
    if squads.len() == 2 && s.lineups.is_empty() {
        s.lineups = squads.into_iter().map(|(_, l)| l).collect();
    }

    // Their meetings, newest first, and the series as it stands.
    let mut latest: Option<(i64, String)> = None;
    for t in v["headToHeadGames"].as_array().into_iter().flatten() {
        let (tid, tab) = (str_of(&t["team"]["id"]), str_of(&t["team"]["abbreviation"]));
        for e in t["events"].as_array().into_iter().flatten() {
            let oab = str_of(&e["opponent"]["abbreviation"]);
            let abbr = |id: String| if id == tid { tab.clone() } else { oab.clone() };
            let cut = |x: String| x.split(" (").next().unwrap_or(&x).trim().to_string();
            let (hs, as_) = (cut(str_of(&e["homeTeamScore"])), cut(str_of(&e["awayTeamScore"])));
            if hs.is_empty() && as_.is_empty() {
                continue;
            }
            let start = parse_time(&str_of(&e["gameDate"])).unwrap_or(0);
            let line = format!("{} {hs} – {as_} {}", abbr(str_of(&e["homeTeamId"])), abbr(str_of(&e["awayTeamId"])));
            s.meetings.push(Meeting { start, line });
            let note = str_of(&e["matchNote"]);
            if !note.is_empty() && latest.as_ref().is_none_or(|(t, _)| start > *t) {
                latest = Some((start, note));
            }
        }
    }
    s.meetings.sort_by_key(|m| std::cmp::Reverse(m.start));
    s.meetings.dedup();
    s.meetings.truncate(5);
    if let Some((_, note)) = latest {
        s.notes.insert(0, format!("Series: {note}"));
    }
}

/// HTML's named characters in plain text ("&dagger;" → "†").
fn unescape(t: &str) -> String {
    t.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&dagger;", "†")
}

/// A story's HTML as plain paragraphs.
fn paragraphs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in html.split("</p>") {
        let mut t = String::new();
        let mut tag = false;
        for ch in chunk.chars() {
            match ch {
                '<' => tag = true,
                '>' => tag = false,
                c if !tag => t.push(c),
                _ => {}
            }
        }
        let t = unescape(&t);
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_finished_match() {
        let v: Value = serde_json::json!({
            "header": { "competitions": [{ "status": { "type": { "state": "post" } }, "competitors": [
                { "homeAway": "home", "team": { "id": "384" } }, { "homeAway": "away", "team": { "id": "360" } } ] }] },
            "boxscore": { "teams": [
                { "team": { "id": "384" }, "statistics": [ { "name": "possessionPct", "displayValue": "36" }, { "name": "passPct", "displayValue": "0.8" }, { "name": "totalShots", "displayValue": "9" } ] },
                { "team": { "id": "360" }, "statistics": [ { "name": "possessionPct", "displayValue": "64" }, { "name": "passPct", "displayValue": "0.9" }, { "name": "totalShots", "displayValue": "25" } ] } ] },
            "rosters": [
                { "homeAway": "home", "team": { "id": "384" }, "formation": "3-4-2-1", "roster": [
                    { "starter": true, "jersey": "1", "formationPlace": "1", "athlete": { "displayName": "Dean Henderson", "shortName": "D. Henderson" }, "position": { "abbreviation": "G" } },
                    { "starter": false, "jersey": "9", "subbedIn": true, "athlete": { "displayName": "Sub Man" }, "stats": [ { "abbreviation": "G", "value": 1.0 } ] } ] },
                { "homeAway": "away", "team": { "id": "360" }, "formation": "4-2-3-1", "roster": [
                    { "starter": true, "jersey": "1", "formationPlace": "1", "athlete": { "displayName": "Senne Lammens" } } ] } ],
            "keyEvents": [
                { "type": { "type": "goal" }, "text": "Goal! Crystal Palace 1, Manchester United 0.", "clock": { "displayValue": "35'" }, "team": { "id": "384" }, "participants": [ { "athlete": { "displayName": "Jean-Philippe Mateta" } } ] },
                { "type": { "type": "penalty---scored" }, "text": "Goal! Crystal Palace 2, Manchester United 0. Mateta converts the penalty.", "clock": { "displayValue": "40'" }, "team": { "id": "384" }, "participants": [ { "athlete": { "displayName": "Jean-Philippe Mateta" } } ] },
                { "type": { "type": "substitution" }, "text": "Substitution", "clock": { "displayValue": "45'" }, "team": { "id": "360" }, "participants": [ { "athlete": { "displayName": "Marcus Rashford" } }, { "athlete": { "displayName": "Joshua Zirkzee" } } ] },
                { "type": { "type": "start-delay" }, "text": "Delay", "clock": { "displayValue": "46'" } } ],
            "article": { "headline": "Palace win", "story": "<p>Mateta &amp; co <a href='x'>won</a>.</p><p>Second.</p>" }
        });
        let s = parse(&v, "1", "soccer");
        assert!(!s.season);
        assert_eq!(s.stats.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["Possession", "Shots", "Pass accuracy"]);
        assert_eq!((s.stats[0].home.as_str(), s.stats[2].away.as_str()), ("36%", "90%"));
        assert_eq!(s.lineups.len(), 2);
        assert_eq!(s.lineups[0].formation, "3-4-2-1");
        assert!(s.lineups[0].players[1].on && s.lineups[0].players[1].goals == 1);
        assert_eq!(s.events.len(), 3);
        assert_eq!((s.events[0].kind, s.events[0].home), (Kind::Goal, Some(true)));
        assert_eq!(s.events[1].kind, Kind::Pen);
        assert_eq!(s.events[2].who, "Marcus Rashford on for Joshua Zirkzee");
        assert_eq!(s.report, ["Mateta & co won.", "Second."]);
    }

    #[test]
    fn a_box_score() {
        let v: Value = serde_json::json!({
            "header": { "competitions": [{ "status": { "type": { "state": "post" } }, "competitors": [
                { "homeAway": "home", "team": { "id": "17" }, "linescores": [ { "displayValue": "29" }, { "displayValue": "26" }, { "displayValue": "22" }, { "displayValue": "28" }, { "displayValue": "10" } ] },
                { "homeAway": "away", "team": { "id": "2" }, "linescores": [ { "displayValue": "30" }, { "displayValue": "25" }, { "displayValue": "20" }, { "displayValue": "30" }, { "displayValue": "8" } ] } ] }] },
            "boxscore": {
                "teams": [
                    { "team": { "id": "17" }, "statistics": [ { "name": "fieldGoalPct", "displayValue": "46" }, { "name": "totalTurnovers", "displayValue": "16" }, { "name": "teamTurnovers", "displayValue": "0" } ] },
                    { "team": { "id": "2" }, "statistics": [ { "name": "fieldGoalPct", "displayValue": "51" }, { "name": "totalTurnovers", "displayValue": "9" }, { "name": "teamTurnovers", "displayValue": "0" } ] } ],
                "players": [ { "team": { "id": "2" }, "statistics": [ {
                    "keys": ["minutes", "points", "rebounds", "assists", "fouls"],
                    "labels": ["MIN", "PTS", "REB", "AST", "PF"],
                    "totals": ["", "115", "35", "28", "25"],
                    "athletes": [
                        { "starter": true, "athlete": { "shortName": "J. Tatum", "position": { "abbreviation": "F" } }, "stats": ["38", "36", "6", "11", "2"] },
                        { "starter": false, "didNotPlay": true, "athlete": { "shortName": "N. Bench" }, "stats": [] } ] } ] } ] }
        });
        let s = parse(&v, "1", "basketball");
        assert_eq!(s.periods, ["Q1", "Q2", "Q3", "Q4", "OT"]);
        assert_eq!(s.lines[1][4], "8");
        assert_eq!(s.stats.iter().map(|x| (x.label.as_str(), x.home.as_str(), x.low)).collect::<Vec<_>>(), [("Field goal %", "46%", false), ("Turnovers", "16", true)]);
        assert_eq!(s.tables.len(), 1);
        let t = &s.tables[0];
        // Fouls aren't one of the columns.
        assert_eq!((t.home, t.cols.len()), (Some(false), 4));
        assert_eq!(t.rows[0].cells, ["38", "36", "6", "11"]);
        assert_eq!(t.total, ["", "115", "35", "28"]);
        assert_eq!(t.foot, "Didn't play: N. Bench");
    }

    #[test]
    fn a_cricket_scorecard() {
        let fig = |pairs: &[(&str, &str)]| serde_json::json!([{ "statistics": { "categories": [ { "stats": pairs.iter().map(|(n, v)| serde_json::json!({ "name": n, "displayValue": v })).collect::<Vec<_>>() } ] } }]);
        let v: Value = serde_json::json!({
            "header": { "competitions": [{ "status": { "type": { "state": "post" }, "summary": "Nepal won by 5 wkts" }, "competitors": [
                { "homeAway": "home", "team": { "id": "33", "displayName": "Nepal", "abbreviation": "NEP" }, "linescores": [ { "period": 1, "runs": 0, "isBatting": false }, { "period": 2, "runs": 200, "wickets": 5, "overs": 40.0, "isBatting": true } ] },
                { "homeAway": "away", "team": { "id": "9", "displayName": "Canada", "abbreviation": "CAN" }, "linescores": [ { "period": 1, "runs": 199, "wickets": 10, "overs": 44.4, "isBatting": true, "description": "all out" } ] } ] }] },
            "notes": [ { "type": "toss", "text": "Canada , elected to bat first" } ],
            "rosters": [
                { "team": { "id": "9" }, "roster": [ { "starter": true, "athlete": { "displayName": "Yuvraaj Samra", "battingName": "YS Samra" }, "position": { "abbreviation": "OBT", "name": "Opening batter" },
                    "linescores": [ { "period": 1, "linescores": fig(&[("batted", "1"), ("runs", "40"), ("ballsFaced", "38"), ("fours", "6"), ("sixes", "1"), ("outs", "1"), ("battingPosition", "1"), ("dismissalCard", "run out")]) } ] } ] },
                { "team": { "id": "33" }, "roster": [ { "starter": true, "captain": true, "athlete": { "displayName": "Sandeep Lamichhane", "battingName": "S Lamichhane" }, "position": { "abbreviation": "BL", "name": "Bowler" },
                    "linescores": [ { "period": 1, "linescores": fig(&[("bowled", "1"), ("overs", "9.4"), ("conceded", "49"), ("wickets", "3"), ("economyRate", "5.06"), ("bowlingPosition", "5"), ("wides", "1")]) } ] } ] } ]
        });
        let s = parse(&v, "1", "cricket");
        assert_eq!(s.result, "Nepal won by 5 wkts");
        assert_eq!(s.notes, ["Toss: Canada, elected to bat first"]);
        assert_eq!(s.innings.len(), 2);
        assert_eq!((s.innings[0].team.as_str(), s.innings[0].score.as_str()), ("Canada", "199 all out (44.4 ov)"));
        assert_eq!(s.innings[1].score, "200/5 (40 ov)");
        assert_eq!(s.innings[0].bat, ["YS Samra 40 (38)"]);
        assert_eq!(s.innings[0].bowl, ["S Lamichhane 3/49"]);
        let titles: Vec<&str> = s.tables.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Canada batting", "Nepal bowling"]);
        // Each innings: who batted, then who bowled at them, under one heading.
        assert!(s.tables.iter().all(|t| t.group == "1st innings · Canada 199 all out (44.4 ov)"));
        assert_eq!((nth(2).as_str(), nth(3).as_str(), nth(11).as_str()), ("2nd", "3rd", "11th"));
        assert_eq!(s.tables[0].rows[0].sub, "run out");
        assert!(s.tables[0].foot.starts_with("Extras 159"));
        assert_eq!(s.tables[1].rows[0].sub, "1w");
        assert!(s.tables[1].rows[0].strong);
        assert_eq!(s.lineups.len(), 2);
        assert!(s.lineups[0].players[0].captain);
        assert_eq!(s.lineups[1].players[0].role, "Opening batter");
        assert_eq!(s.stats[0].label, "Runs");
    }

    #[test]
    fn tries_again_only_when_it_might_help() {
        assert!(passing("HTTP 502") && passing("HTTP 503") && passing("HTTP 429") && passing("timed out"));
        assert!(!passing("HTTP 404") && !passing("unreadable response"));
    }

    #[test]
    fn a_cricket_preview() {
        let v: Value = serde_json::json!({
            "header": { "competitions": [{ "status": { "type": { "state": "pre" } }, "competitors": [
                { "homeAway": "home", "team": { "id": "6", "abbreviation": "IND" } }, { "homeAway": "away", "team": { "id": "8", "abbreviation": "SL" } } ] }] },
            "notes": [ { "type": "hoursofplay", "text": "14.00 start" } ],
            "squads": [
                { "team": { "id": "8" }, "athletes": [ { "displayName": "Kusal Mendis", "keeper": true, "position": { "name": "Wicketkeeper batter", "abbreviation": "WBT" } } ] },
                { "team": { "id": "6" }, "athletes": [ { "displayName": "Shubman Gill", "captain": true, "position": { "name": "Top-order batter", "abbreviation": "TBT" } } ] } ],
            "headToHeadGames": [ { "team": { "id": "6", "abbreviation": "IND" }, "events": [
                { "gameDate": "2026-12-13T08:30Z", "homeTeamId": "6", "awayTeamId": "8", "homeTeamScore": "340", "awayTeamScore": "345/4 (42.1/50 ov, target 341)", "opponent": { "abbreviation": "SL" }, "matchNote": "Sri Lanka led the 3-match series 1-0" } ] } ],
            "news": { "articles": [ { "headline": "Sri Lanka win", "description": "A first in years." } ] }
        });
        let s = parse(&v, "1", "cricket");
        assert!(s.season);
        assert_eq!(s.lineups.len(), 2);
        assert_eq!((s.lineups[0].players[0].name.as_str(), s.lineups[0].players[0].captain), ("Shubman Gill", true));
        assert_eq!(s.lineups[1].players[0].pos, "WK");
        assert_eq!(s.meetings[0].line, "IND 340 – 345/4 SL");
        assert_eq!(s.notes, ["Series: Sri Lanka led the 3-match series 1-0", "Hours: 14.00 start"]);
        assert_eq!((s.headline.as_str(), s.report.len()), ("Sri Lanka win", 1));
    }

    #[test]
    fn chances_from_the_odds() {
        let v: Value = serde_json::json!({
            "header": { "competitions": [{ "status": { "type": { "state": "pre" } }, "competitors": [
                { "homeAway": "home", "team": { "id": "359" } }, { "homeAway": "away", "team": { "id": "360" } } ] }] },
            "pickcenter": [ { "homeTeamOdds": { "moneyLine": -280 }, "awayTeamOdds": { "moneyLine": 650 }, "drawOdds": { "moneyLine": 425.0 } } ]
        });
        let s = parse(&v, "1", "soccer");
        let c = s.chance.expect("chances");
        assert!((c.iter().sum::<f32>() - 1.0).abs() < 0.001);
        assert!(c[0] > 0.6 && c[2] < 0.15);
    }
}
