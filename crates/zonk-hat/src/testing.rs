//! Pretend pins for this crate's tests. They remember how they were used.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use zonk_board::{Place, Wire};

use crate::gpio::{Edge, Line, PinFault, Pins, Setup};

/// The pins. Copies share the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakePins(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    log: Vec<String>,
    taken: BTreeSet<u32>,
    outputs: BTreeSet<u32>,
    levels: BTreeMap<u32, bool>,
    failing: bool,
    edges: VecDeque<Option<Edge>>,
    /// Given for every edge that isn't in `edges`.
    echo_micros: Option<u64>,
    clock_ns: u64,
    rising_next: bool,
}

pub fn place(socket: &str, wire: Wire) -> Place {
    let socket = socket.into();
    Place { socket, wire }
}

impl FakePins {
    /// How pins were set up, such as `16 Output`.
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    pub fn fail(&self) {
        self.state().failing = true;
    }

    pub fn level(&self, pin: u32) -> bool {
        self.state().levels.get(&pin).copied().unwrap_or(false)
    }

    pub fn set_level(&self, pin: u32, on: bool) {
        self.state().levels.insert(pin, on);
    }

    pub fn leave_as_output(&self, pin: u32) {
        self.state().outputs.insert(pin);
    }

    /// The next edges, as rising and microseconds. `None` is a wait that ends without one.
    pub fn give_edges(&self, edges: &[Option<(bool, u64)>]) {
        let edges = edges.iter().map(|edge| {
            edge.map(|(rising, micros)| Edge {
                rising,
                at_ns: micros * 1_000,
            })
        });
        self.state().edges.extend(edges);
    }

    /// Answers every later ping with an echo this long, or not at all.
    pub fn echo(&self, micros: Option<u64>) {
        self.state().echo_micros = micros;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
}

impl Pins for FakePins {
    fn open(&self, pin: u32, setup: Setup) -> Result<Box<dyn Line>, PinFault> {
        let mut state = self.state();
        if !state.taken.insert(pin) {
            return Err(PinFault("Device or resource busy".into()));
        }
        state.log.push(format!("{pin} {setup:?}"));
        let pins = self.clone();
        Ok(Box::new(FakeLine { pins, pin }))
    }

    fn is_output(&self, pin: u32) -> Result<bool, PinFault> {
        Ok(self.state().outputs.contains(&pin))
    }
}

#[derive(Debug)]
struct FakeLine {
    pins: FakePins,
    pin: u32,
}

impl FakeLine {
    fn working(&self) -> Result<MutexGuard<'_, State>, PinFault> {
        let state = self.pins.state();
        if state.failing {
            Err(PinFault("unplugged".into()))
        } else {
            Ok(state)
        }
    }
}

impl Line for FakeLine {
    fn set(&self, on: bool) -> Result<(), PinFault> {
        self.working()?.levels.insert(self.pin, on);
        Ok(())
    }

    fn is_on(&self) -> Result<bool, PinFault> {
        let state = self.working()?;
        Ok(state.levels.get(&self.pin).copied().unwrap_or(false))
    }

    fn change(&self, setup: Setup) -> Result<(), PinFault> {
        let mut state = self.working()?;
        state.log.push(format!("{} {setup:?}", self.pin));
        Ok(())
    }

    fn next_edge(&self, limit: Duration) -> Result<Option<Edge>, PinFault> {
        let mut state = self.working()?;
        if limit.is_zero() {
            return Ok(None);
        }
        if let Some(edge) = state.edges.pop_front() {
            return Ok(edge);
        }
        let Some(micros) = state.echo_micros else {
            return Ok(None);
        };
        state.rising_next = !state.rising_next;
        state.clock_ns += micros * 1_000;
        Ok(Some(Edge {
            rising: state.rising_next,
            at_ns: state.clock_ns,
        }))
    }
}

impl Drop for FakeLine {
    fn drop(&mut self) {
        self.pins.state().taken.remove(&self.pin);
    }
}
