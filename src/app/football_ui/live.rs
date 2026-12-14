//! Sports' Live tab: every match on now among the teams and leagues you follow, its score
//! and minute as they change (every 30 seconds), and those starting in the next 12 hours. A switch on
//! each puts it in the corner: while a match switched on is being played the glance stays on
//! it (turning between them when there are several), and goes back to your teams after.

use super::*;

const LROW: f32 = 58.0;
/// "Starting soon": kick-offs this far ahead.
const SOON: i64 = 12 * 3600;

enum LiveItem {
    Head(String),
    Game(usize),
}

impl App {
    /// A match in the corner: switched on in the Live tab, or (unless switched off there) one
    /// of the teams the corner shows plays in it.
    pub(super) fn fb_pinned(&self, m: &Match) -> bool {
        let c = &self.fb.corner;
        if c.pins.contains(&m.id) {
            return true;
        }
        !c.unpins.contains(&m.id) && self.fb_glance_teams().iter().any(|t| m.has(&t.id))
    }

    /// The live matches the corner stays on (places in the data).
    pub(super) fn fb_pinned_live(&self) -> Vec<usize> {
        let ms = &self.fb.data.matches;
        (0..ms.len()).filter(|&i| ms[i].state == State::Live && self.fb_pinned(&ms[i])).collect()
    }

    /// The one the corner is on now, of those.
    pub(super) fn fb_pinned_now(&self) -> Option<usize> {
        let p = self.fb_pinned_live();
        p.get(self.fb.glance_live % p.len().max(1)).copied()
    }

    /// The live matches, and those starting in the next 12 hours, of what you follow (teams and leagues).
    fn fb_live_list(&self) -> (Vec<usize>, Vec<usize>) {
        let f = &self.fb.follows;
        let ms = &self.fb.data.matches;
        let now = football::now_unix();
        let mine = |m: &Match| f.in_match(m) || f.follows_league(&m.league);
        let live: Vec<usize> = (0..ms.len()).filter(|&i| ms[i].state == State::Live && mine(&ms[i])).collect();
        let soon: Vec<usize> = (0..ms.len()).filter(|&i| ms[i].state == State::Pre && ms[i].start > now - 600 && ms[i].start <= now + SOON && mine(&ms[i])).collect();
        (live, soon)
    }

    /// How many matches of what you follow are on now (for the tab's label).
    pub(super) fn fb_live_all(&self) -> usize {
        self.fb_live_list().0.len()
    }

    pub(super) fn fb_draw_live(&mut self, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let (live, soon) = self.fb_live_list();
        let ms = self.fb.data.matches.clone();
        if live.is_empty() && soon.is_empty() {
            let msg = if !self.fb.data.loaded { "Fetching matches…" } else { "Nothing on now or in the next 12 hours among what you follow. Follow a league to see all its matches here." };
            let r = R::new(x0, y, x1, y + 64.0);
            self.r.fill_round(r, 14.0, th.bg2.a(0.35));
            self.r.icon(G_BALL, R::xywh(x0 + 14.0, y, 28.0, 64.0), 18.0, th.subtext);
            self.r.text(msg, R::new(x0 + 50.0, y, x1 - 14.0, y + 64.0), 12.0, 600, th.subtext, Align::Left);
            return;
        }
        let mut items: Vec<LiveItem> = Vec::new();
        if live.is_empty() {
            items.push(LiveItem::Head("NOTHING ON RIGHT NOW".into()));
        } else {
            items.push(LiveItem::Head(format!("ON NOW · {}", live.len())));
            items.extend(live.iter().map(|&i| LiveItem::Game(i)));
        }
        if !soon.is_empty() {
            items.push(LiveItem::Head("STARTING IN THE NEXT 12 HOURS · SWITCH ONE ON TO HAVE IT IN THE CORNER".into()));
            items.extend(soon.iter().map(|&i| LiveItem::Game(i)));
        }
        let heights: Vec<f32> = items.iter().map(|it| if matches!(it, LiveItem::Head(_)) { 24.0 } else { LROW }).collect();
        let heads: Vec<bool> = items.iter().map(|it| matches!(it, LiveItem::Head(_))).collect();
        let pages = Self::fb_pages_kept(&heights, &heads, bottom - y);
        self.fb.live_pages = pages.len();
        self.fb.live_page = self.fb.live_page.min(pages.len() - 1);
        let (p, n) = (self.fb.live_page, self.fb.live_pages);
        self.fb_pager(x1, y - 2.0, p, n, FbBtn::LivePage);
        let mut yy = y;
        let mut first = true;
        for k in pages[p].clone() {
            match &items[k] {
                LiveItem::Head(h) => {
                    let right = if first { "IN CORNER" } else { "" };
                    self.r.text(h, R::new(x0 + 4.0, yy, x1 - if n > 1 { 100.0 } else { 0.0 }, yy + 18.0), 9.5, 800, if h.starts_with("ON NOW") { th.good } else { th.subtext }, Align::Left);
                    if !right.is_empty() && n <= 1 {
                        self.r.text(right, R::new(x0, yy, x1 - 4.0, yy + 18.0), 9.0, 800, th.subtext, Align::Right);
                    }
                    first = false;
                    yy += 24.0;
                }
                LiveItem::Game(i) => {
                    self.fb_live_row(&ms[*i], *i, x0, x1, yy);
                    yy += LROW;
                }
            }
        }
    }

    /// A match on the Live tab: when (or the minute), both sides and the score, who scored,
    /// and its switch for the corner. Clicking the rest opens its page.
    fn fb_live_row(&mut self, m: &Match, i: usize, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let live = m.state == State::Live;
        let row = R::new(x0, y, x1, y + LROW - 6.0);
        let open = FbBtn::Sheet(i);
        let hot = self.hot == Some(Btn::Fb(open));
        self.r.fill_round(row, 12.0, if hot { th.hover } else if live { th.good.a(0.09) } else { th.bg2.a(0.5) });
        if live {
            self.r.fill_round(R::new(x0, y + 10.0, x0 + 3.0, row.y1 - 10.0), 1.5, th.good);
        }
        // Left: the minute (pulsing), else the kick-off; the competition under it.
        let lx = x0 + 14.0;
        let top = R::new(lx, y + 6.0, x0 + 120.0, y + 24.0);
        if live {
            let pulse = 0.5 + 0.5 * (self.t0.elapsed().as_secs_f32() * 3.0).sin().abs();
            self.r.circle(lx + 3.0, top.cy(), 3.2, th.good.a(0.4 + 0.6 * pulse));
            self.r.text(&util::clip(&live_clock(&m.detail, &m.league), 12), R::new(lx + 11.0, top.y0, top.x1, top.y1), 11.0, 800, th.good, Align::Left);
            self.dirty = true;
        } else {
            self.r.text(&format!("{} · {}", football::day(m.start), football::clock(m.start)), top, 10.5, 800, th.text.a(0.9), Align::Left);
        }
        let lg = self.fb_league(&m.league);
        self.fb_logo_at(&lg, R::xywh(lx, y + 28.0, 14.0, 14.0), th.subtext);
        let lname = if m.league_name.is_empty() { lg.name.clone() } else { m.league_name.clone() };
        self.r.text(&util::clip(&lname, 16), R::new(lx + 18.0, y + 26.0, x0 + 130.0, y + 44.0), 9.5, 600, th.subtext, Align::Left);

        // Right: the switch.
        let pinned = self.fb_pinned(m);
        let sw = R::new(x1 - 54.0, row.cy() - 10.0, x1 - 16.0, row.cy() + 10.0);
        let pin = FbBtn::LivePin(i);
        let hot_pin = self.hot == Some(Btn::Fb(pin));
        if hot_pin {
            self.r.fill_round(sw.inset(-5.0), 14.0, th.hover);
        }
        self.fb_switch(sw, pinned);

        // Middle: home, the score, away; who scored under it.
        let mx0 = x0 + 136.0;
        let mx1 = x1 - 70.0;
        let cx = (mx0 + mx1) / 2.0;
        let line_y = y + 4.0;
        if m.is_field() {
            self.r.text(&util::clip(&m.line(), 60), R::new(mx0, line_y, mx1, line_y + 22.0), 12.0, 700, th.text, Align::Left);
        } else {
            let worded = m.home.text.is_some() || m.away.text.is_some();
            let score = if m.state == State::Pre {
                "vs".to_string()
            } else if worded {
                "v".to_string()
            } else {
                let (h, a) = m.scores();
                format!("{h} – {a}")
            };
            let half = ((self.text_width_at(&score, 13.0, 800) + 18.0) / 2.0).max(26.0);
            let sb = R::new(cx - half, line_y + 1.0, cx + half, line_y + 23.0);
            self.r.fill_round(sb, 7.0, if live { th.good.a(0.2) } else { th.bg.a(0.0) });
            self.r.text(&score, sb, if m.state == State::Pre { 10.5 } else { 13.0 }, 800, if m.state == State::Pre { th.subtext } else { th.text }, Align::Center);
            let cs = 20.0;
            self.fb_crest_at(&m.home.id, &m.home.abbr, R::xywh(sb.x0 - 8.0 - cs, line_y + 2.0, cs, cs));
            self.fb_crest_at(&m.away.id, &m.away.abbr, R::xywh(sb.x1 + 8.0, line_y + 2.0, cs, cs));
            let f = self.fb.follows.clone();
            for (s, home) in [(&m.home, true), (&m.away, false)] {
                let followed = f.follows_team(&s.id);
                let name = match &s.text {
                    Some(t) => format!("{} {}", util::clip(&s.short, 14), t.replace(" ov)", ")")),
                    None => util::clip(&s.short, 18),
                };
                let col = if f.is_favourite(&s.id) { self.fb_accent() } else { th.text };
                let r = if home { R::new(mx0, line_y, sb.x0 - 14.0 - cs, line_y + 24.0) } else { R::new(sb.x1 + 14.0 + cs, line_y, mx1, line_y + 24.0) };
                self.r.text(&name, r, 12.0, if followed { 800 } else { 600 }, col, if home { Align::Right } else { Align::Left });
            }
        }
        // Under it: who scored (the last few), else where.
        let goals: Vec<String> = m.goals.iter().rev().take(4).rev().map(|g| format!("{} {}{}", g.who.rsplit(' ').next().unwrap_or(&g.who), g.minute, if g.pen { " (P)" } else if g.own { " (OG)" } else { "" })).collect();
        let under = if !goals.is_empty() {
            goals.join("  ·  ")
        } else if !m.note.is_empty() && !m.is_field() {
            m.note.clone()
        } else {
            m.venue.clone()
        };
        if !under.is_empty() {
            self.r.text(&util::clip(&under, 70), R::new(mx0, y + 28.0, mx1, y + 46.0), 10.0, 600, th.subtext, Align::Center);
        }
        // The switch first: it wins over the row.
        self.buttons.push((sw.inset(-6.0), Btn::Fb(pin)));
        if has_sheet(m) {
            self.buttons.push((row, Btn::Fb(open)));
        }
    }

    /// The Live tab's buttons: a match in the corner or not; its pages.
    pub(super) fn fb_live_click(&mut self, b: FbBtn) {
        match b {
            FbBtn::LivePin(i) => {
                let Some(m) = self.fb.data.matches.get(i).cloned() else { return };
                let on = self.fb_pinned(&m);
                let mut c = self.fb.corner.clone();
                c.pins.retain(|x| x != &m.id);
                c.unpins.retain(|x| x != &m.id);
                let mine = self.fb_glance_teams().iter().any(|t| m.has(&t.id));
                match (on, mine) {
                    (true, true) => c.unpins.push(m.id.clone()),
                    (false, false) => c.pins.push(m.id.clone()),
                    _ => {}
                }
                // Only matches still about (the rest are over).
                let ids: Vec<&String> = self.fb.data.matches.iter().map(|m| &m.id).collect();
                if !ids.is_empty() {
                    c.pins.retain(|x| ids.contains(&x));
                    c.unpins.retain(|x| ids.contains(&x));
                }
                c.save();
                self.fb.corner = c;
                // The corner goes to it at once.
                if !on {
                    if let Some(k) = self.fb_pinned_live().iter().position(|&j| j == i) {
                        self.fb.glance_live = k;
                    }
                }
                self.fb.glance_turned = Some(Instant::now());
            }
            FbBtn::LivePage(d) => {
                self.fb.live_page = (self.fb.live_page as i32 + d).clamp(0, self.fb.live_pages.max(1) as i32 - 1) as usize;
            }
            _ => {}
        }
    }
}
