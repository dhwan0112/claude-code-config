use std::time::Instant;

use winit::event_loop::EventLoopProxy;

use super::app_settings::RESIZE_QUIET;
use super::{UserEvent, Win};
use crate::config::{Config, SysbarPosition};
use crate::sysbar::{Bar, BarInput, Card, Side, Slots};
use crate::sysbar_place::{self, Ask, Place};
use crate::sysusage::{self, Gpu, Runner, Sample, Sampler};

#[derive(Default)]
pub(super) struct Sysbar {
    runner: Option<Runner>,
    input: BarInput,
    slots: Slots,
    hidden: bool,
    occluded: bool,
}

pub(super) fn side_of(p: SysbarPosition) -> Side {
    match p {
        SysbarPosition::Right => Side::Right,
        SysbarPosition::Left => Side::Left,
    }
}

fn from_list(listed: Option<&[Gpu]>) -> (BarInput, Slots) {
    let gpus = listed.unwrap_or_default().iter().map(|g| Card::new(&g.key, &g.name, None)).collect();
    let input = BarInput { cpu: None, ram: None, gpus };
    let slots = if listed.is_some() { Slots::freeze(&input) } else { Slots::default() };
    (input, slots)
}

impl Sysbar {
    pub(super) fn start(cfg: &Config, proxy: &EventLoopProxy<UserEvent>) -> Sysbar {
        let mut s = Sysbar::default();
        s.steer(cfg, proxy);
        s
    }

    fn steer(&mut self, cfg: &Config, proxy: &EventLoopProxy<UserEvent>) {
        let visible = !self.hidden;
        let (input, slots) = (&mut self.input, &mut self.slots);
        sysusage::steer(&mut self.runner, sysusage::plan(cfg), |interval| {
            let mut sampler = Sampler::new();
            let t = Instant::now();
            let listed = sampler.list();
            (*input, *slots) = from_list(listed.as_deref());
            log::info!(
                "sysbar: measuring every {} ms, {} cards listed in {:.1} ms{}",
                interval.as_millis(),
                input.gpus.len(),
                t.elapsed().as_secs_f64() * 1000.0,
                if listed.is_some() { "" } else { " (no list: the first sample settles the cards)" }
            );
            let proxy = proxy.clone();
            Runner::start(sampler, interval, visible, move |s| {
                let _ = proxy.send_event(UserEvent::Sysbar(s));
            })
        });
    }

    fn sample(&mut self, s: &Sample) -> bool {
        self.input = BarInput::from(s);
        let settled = self.slots.settle(&self.input);
        if settled {
            log::info!("sysbar: slots settled from the first measured sample");
        }
        settled
    }

    pub(super) fn freeze(&mut self) {
        if !self.slots.settled() {
            return;
        }
        let waiting = self.slots.unshown(&self.input);
        let next = Slots::freeze(&self.input);
        if next != self.slots {
            log::info!("sysbar: cards frozen again at the person's act ({waiting} new, {} now)", next.cells() - 2);
        }
        self.slots = next;
    }

    fn visible(&mut self, v: bool) {
        if v == !self.hidden {
            return;
        }
        self.hidden = !v;
        if let Some(r) = &self.runner {
            log::debug!("sysbar: {}", if v { "shown, measuring" } else { "hidden, paused" });
            r.set_visible(v);
        }
    }
}

fn ask(cfg: &Config, cols: u16, rows: u16, sidebar: u16) -> Ask {
    let plan = sysusage::plan(cfg);
    Ask { cols, rows, on: plan.is_some(), side: plan.map_or(Side::Right, |p| side_of(p.position)), sidebar }
}

impl Sysbar {
    pub(super) fn reserved(&self, cfg: &Config, cols: u16, rows: u16, sidebar: u16) -> u16 {
        sysbar_place::reserved(ask(cfg, cols, rows, sidebar), &self.slots)
    }
}

impl Win {
    pub(super) fn sysbar_place(&self) -> Place {
        sysbar_place::place(ask(&self.cfg, self.grid.cols, self.grid.rows, self.panel_cols()), &self.sysbar.slots)
    }

    pub(super) fn sysbar_bar(&self) -> Option<Bar> {
        self.sysbar_place().lay(&self.sysbar.input, &self.sysbar.slots)
    }

    fn sysbar_text(&self) -> Option<Vec<String>> {
        self.sysbar_bar().map(|b| (0..b.rows).map(|r| b.row_text(r)).collect())
    }

    pub(super) fn sysbar_owns_pointer(&self) -> bool {
        let (_, row) = self.pointer();
        self.sysbar_place().owns(row)
    }

    pub(super) fn sysbar_sample(&mut self, s: Sample) {
        if self.sysbar.runner.is_none() {
            return;
        }
        let before = self.sysbar_text();
        if self.sysbar.sample(&s) {
            self.relayout();
        } else if self.sysbar_text() != before {
            self.recompose();
        }
    }

    pub(super) fn sysbar_visibility(&mut self) {
        let shown = !self.sysbar.occluded
            && self.size.width > 0
            && self.size.height > 0
            && self.window.is_minimized() != Some(true);
        self.sysbar.visible(shown);
    }

    pub(super) fn sysbar_occluded(&mut self, occluded: bool) {
        self.sysbar.occluded = occluded;
        self.sysbar_visibility();
    }

    pub(super) fn sysbar_config(&mut self, old: &Config, before: Place) -> bool {
        self.sysbar.steer(&self.cfg, &self.proxy);
        self.sysbar.freeze();
        let toggled = old.sysbar != self.cfg.sysbar;
        let moved = self.sysbar_place().foot() != before.foot();
        if toggled || moved {
            log::info!("sysbar: {}; one relayout", if self.cfg.sysbar { "on" } else { "off" });
            self.pending_relayout = Some(Instant::now() + RESIZE_QUIET);
        }
        toggled
            || moved
            || old.sysbar_position != self.cfg.sysbar_position
            || old.sysbar_interval_ms != self.cfg.sysbar_interval_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(key: &str, name: &str, percent: Option<u8>) -> Gpu {
        Gpu { key: key.into(), name: name.into(), percent }
    }

    fn sample(gpus: Vec<Gpu>) -> Sample {
        Sample { cpu: Some(12), ram: Some(48), gpus }
    }

    #[test]
    fn the_listed_cards_settle_the_slots_before_the_first_value() {
        let listed = [gpu("0000:03:00.0", "B580", None), gpu("0000:c5:00.0", "780M", None)];
        let (input, slots) = from_list(Some(&listed));
        assert!(slots.settled());
        assert_eq!(slots.cells(), 4, "CPU, RAM and both listed cards before the first frame");
        assert_eq!((input.cpu, input.ram), (None, None), "every cell shows -- until the thread's first sample");
        assert_eq!(
            input,
            BarInput { cpu: None, ram: None, gpus: listed.iter().map(|g| Card::new(&g.key, &g.name, None)).collect() }
        );
        let mut s = Sysbar { input, slots: slots.clone(), ..Sysbar::default() };
        let values = sample(vec![gpu("0000:03:00.0", "B580", Some(71)), gpu("0000:c5:00.0", "780M", Some(3))]);
        assert!(!s.sample(&values), "the first values settle nothing, so the window relays out nothing");
        assert_eq!(s.slots, slots);
        let mut plugged = values.gpus.clone();
        plugged.push(gpu("0000:07:00.0", "7800", Some(9)));
        assert!(!s.sample(&sample(plugged)), "a card plugged in later waits for the person's act");
        assert_eq!(s.slots, slots);
        s.freeze();
        assert_eq!(s.slots.cells(), 5, "the act shows it");
    }

    #[test]
    fn without_a_list_the_first_sample_settles_the_cards_once() {
        let (input, slots) = from_list(None);
        assert!(!slots.settled());
        assert!(input.gpus.is_empty());
        let mut s = Sysbar { input, slots, ..Sysbar::default() };
        s.freeze();
        assert!(!s.slots.settled(), "an act before the first sample waits for it");
        let two = sample(vec![gpu("0000:03:00.0", "B580", None), gpu("0000:c5:00.0", "780M", None)]);
        assert!(s.sample(&two), "the first sample settles the cards: the one relayout, part of the window's start");
        assert_eq!(s.slots.cells(), 4);
        let mut three = two.gpus.clone();
        three.push(gpu("0000:07:00.0", "7800", None));
        assert!(!s.sample(&sample(three)), "later samples wait for an act");
        assert_eq!(s.slots.cells(), 4);
    }
}
