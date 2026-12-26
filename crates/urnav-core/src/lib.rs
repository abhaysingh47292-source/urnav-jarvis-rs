//! Urnav Jarvis v2 core engine:
//! Freefall-compatible session, safety gate, privacy masking, consent, owner proof,
//! embedded WS brain server, dual-brain router (Ollama / Gemini / OpenRouter),
//! shared config schema, voice/FFT pipeline, and modular gated tools.

pub mod agent_loop;
pub mod backend;
pub mod brain;
pub mod config;
pub mod consent;
pub mod disclosure;
pub mod env_loader;
pub mod fakes;
pub mod input_inject;
pub mod intent_bypass;
pub mod lines;
pub mod media;
pub mod owner;
pub mod plan;
pub mod privacy;
pub use urnav_protocol as protocol;
pub mod runner;
pub mod safety;
pub mod session;
pub mod tool_schema;
pub mod tools;
pub mod transport;
pub mod typed;
pub mod voice;
pub mod ws;

pub use config::UrnavConfig;
pub use session::{Client, ClientConfig};
