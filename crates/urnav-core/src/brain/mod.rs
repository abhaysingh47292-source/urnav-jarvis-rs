//! Urnav Jarvis v2 Brain layer:
//! - `pycompat`, `lines`, `gate`: verbatim Freefall safety gate, line grammar & deny rules.
//! - `router`: dual-brain LLM provider trait (Local Ollama `qwen2.5:1.5b` + Gemini + OpenRouter).
//! - `server`: embedded loopback Freefall v1 WebSocket server with auto port fallback.

pub mod gate;
pub mod lines;
pub mod pycompat;
pub mod router;
pub mod server;
