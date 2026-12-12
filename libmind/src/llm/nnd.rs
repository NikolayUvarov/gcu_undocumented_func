//! Local model-service (`nnd`, `idl/nn.wit` 1.0, `SLOT_NN`) bridge for `libmind::llm`, `ask` and `agent` (260-AGT-0004).
//!
//! `nnd` currently loads and runs checked `nrl.model/0` numeric `f64` row graphs within per-session budgets (262-APP-0112).
//! It does not yet serve autoregressive text tokenization, decoder-transformer streaming or JSON tool generation. Per
//! MC-12.3 (intentions are not guarantees), this adapter queries `nnd`'s genuine live status and loaded models over
//! `SLOT_NN` (requiring zero network authority) and refuses generative LLM turns with an explicit `(MC-12.3)` message.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use super::models::ModelInfo;

/// Pinned `idl/nn.wit` interface version (`package mind:nn@1.0.0`, MC-12.4).
pub const NND_VERSION_1_0: &str = "1.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NndServiceStatus {
    pub quota_bytes: u64,
    pub used_bytes: u64,
    pub workers_active: u32,
    pub workers_max: u32,
    pub loaded_models: u32,
    pub active_sessions: u32,
    pub active_badges: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NndLoadedModel {
    pub id_hex: String,
    pub name: String,
    pub inputs: u32,
    pub outputs: u32,
    pub rows_max: u32,
    pub bytes: u64,
    pub sessions: u32,
    pub licence: String,
}

/// Abstract `nnd` client so host tests can verify model discovery and `(MC-12.3)` refusal identically to `SLOT_NN`.
pub trait NndBackend {
    fn status(&mut self) -> Result<NndServiceStatus, String>;
    fn models_page(&mut self, start: u32) -> Result<Vec<NndLoadedModel>, String>;
}

pub fn hex_encode_32(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

/// Queries `nnd`'s live service status and pages up to 64 loaded `nrl.model/0` models.
pub fn inspect_nnd(backend: &mut dyn NndBackend) -> Result<(NndServiceStatus, Vec<NndLoadedModel>), String> {
    let st = backend.status()?;
    let mut loaded = Vec::new();
    let mut start = 0u32;
    while start < 64 {
        let page = backend.models_page(start)?;
        if page.is_empty() {
            break;
        }
        let page_len = page.len() as u32;
        loaded.extend(page);
        if page_len < 8 {
            break;
        }
        start += page_len;
    }
    Ok((st, loaded))
}

/// Projects loaded `nnd` numeric packages into `ModelInfo` entries for `ask models` / `agent --line models`.
pub fn nnd_models_to_info(loaded: &[NndLoadedModel]) -> Vec<ModelInfo> {
    loaded
        .iter()
        .map(|m| {
            let short_id = m.id_hex.get(..12).unwrap_or(m.id_hex.as_str());
            let lic = if m.licence.is_empty() { String::new() } else { format!(" licence={}", m.licence) };
            ModelInfo {
                id: if m.name.is_empty() { m.id_hex.clone() } else { m.name.clone() },
                display_name: Some(format!(
                    "nrl.model/0 numeric graph ({} f64 in -> {} f64 out, rows<={}, {} B, id={}..{})",
                    m.inputs, m.outputs, m.rows_max, m.bytes, short_id, lic
                )),
                context_window: None,
                max_output_tokens: None,
            }
        })
        .collect()
}

/// Formats an honest `(MC-12.3)` refusal for generative LLM / tool-calling requests against `nnd` (`mind:nn@1.0.0`).
pub fn honest_generative_refusal(
    status: &NndServiceStatus,
    loaded: &[NndLoadedModel],
    requested_model: &str,
) -> String {
    let quota_mib = status.quota_bytes >> 20;
    let loaded_note = if loaded.is_empty() {
        String::from("0 packages loaded")
    } else {
        let names: Vec<&str> = loaded.iter().map(|m| if m.name.is_empty() { m.id_hex.as_str() } else { m.name.as_str() }).collect();
        format!("loaded: {}", names.join(", "))
    };
    format!(
        "LOCAL NND (mind:nn@1.0.0, quota={} MiB, workers={}/{}, {}) EXECUTES CHECKED nrl.model/0 NUMERIC f64 ROW GRAPHS ONLY; \
         AUTOREGRESSIVE TEXT AND TOOL GENERATION FOR {:?} IS NOT IMPLEMENTED IN nnd YET — CONFIGURE AN HTTPS OR OPENAI-COMPATIBLE ENDPOINT UNTIL 262'S DECODER RUNTIME LANDS (MC-12.3)",
        quota_mib, status.workers_active, status.workers_max, loaded_note, requested_model
    )
}

#[cfg(target_os = "none")]
pub struct NndService(pub crate::ipc::Endpoint);

#[cfg(target_os = "none")]
impl NndBackend for NndService {
    fn status(&mut self) -> Result<NndServiceStatus, String> {
        let st = crate::idl::wire::with_timeout(5000, || crate::idl::nn::status(self.0))
            .map_err(|e| format!("SLOT_NN status IPC failed: {:?}", e))?;
        Ok(NndServiceStatus {
            quota_bytes: st.quota,
            used_bytes: st.used,
            workers_active: st.workers,
            workers_max: st.workers_max,
            loaded_models: st.models,
            active_sessions: st.sessions,
            active_badges: st.badges,
        })
    }

    fn models_page(&mut self, start: u32) -> Result<Vec<NndLoadedModel>, String> {
        let list = crate::idl::wire::with_timeout(5000, || crate::idl::nn::models(self.0, start))
            .map_err(|e| format!("SLOT_NN models IPC failed: {:?}", e))?;
        let mut out = Vec::with_capacity(list.len());
        for m in list.as_slice() {
            out.push(NndLoadedModel {
                id_hex: hex_encode_32(m.id.as_slice()),
                name: String::from(m.name.as_str()),
                inputs: m.inputs,
                outputs: m.outputs,
                rows_max: m.rows_max,
                bytes: m.bytes,
                sessions: m.sessions,
                licence: String::from(m.licence.as_str()),
            });
        }
        Ok(out)
    }
}
