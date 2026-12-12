//! Poko's superpowers: an agent loop on a worker thread that talks to a model
//! provider (Claude, GPT, Gemini, Bedrock, or an installed AI CLI), runs tools
//! on your machine (risky ones only after you click ✔), and streams what it's
//! doing back to the pet.
//!
//! The UI thread never blocks: it polls `AgentHandle::rx` once per loop pass.

pub mod anthropic;
pub mod cli;
pub mod config;
pub mod gemini;
pub mod hands;
pub mod llm;
pub mod openai;
pub mod persona;
pub mod run;
pub mod sigv4;
pub mod sse;
pub mod tools;
pub mod usage;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

/// Agent thread -> pet.
#[derive(Debug, Clone)]
pub enum AgentEv {
    /// short live status for the bubble ("🔍 searching files…")
    Status(String),
    /// a chunk of the reply as it streams
    Text(String),
    /// a risky step wants your OK
    Confirm { id: u64, what: String },
    /// what she should look like right now: think, type, search, read, success, fail
    Anim(&'static str),
    /// something only the pet can do (reminders, memory, moods)
    Pet(PetAct),
    /// finished: the final reply and the updated conversation
    /// `cost`: what the provider reported (the Claude CLI does), `model`: for pricing
    Done { text: String, history: Vec<serde_json::Value>, usage: (u64, u64), cost: Option<f64>, model: String },
    Error(String),
}

/// Actions the agent asks the pet to perform (they touch pet state).
#[derive(Debug, Clone)]
pub enum PetAct {
    Remind { in_secs: f64, what: String },
    Remember(String),
    Forget(String),
    Notify(String),
    Animate(String),
    /// a watcher or schedule to keep (JSON: kind check|daily, …; see hands.rs)
    Watch(serde_json::Value),
    /// stop watchers whose label contains this ("all" = every one)
    Unwatch(String),
}

/// Pet -> agent thread.
#[derive(Debug, Clone)]
pub enum AgentCmd {
    Confirm { id: u64, ok: bool },
}

pub struct AgentHandle {
    pub rx: Receiver<AgentEv>,
    pub tx: Sender<AgentCmd>,
    pub cancel: Arc<AtomicBool>,
}

impl AgentHandle {
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// What the pet knows about the moment, handed to the agent with each task.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub pet_name: String,
    pub dog: bool,
    /// "sleepy, a bit hungry, very happy"
    pub mood: String,
    pub active_window: String,
    /// local time, "Fri 12 Dec 2026 14:05"
    pub local_time: String,
    /// things she remembers about you (notes)
    pub memory: Vec<String>,
    pub os: String,
}
