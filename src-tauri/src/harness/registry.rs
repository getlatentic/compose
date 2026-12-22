//! Compose's harness set: the agent-harness built-ins plus the providers that
//! need host-supplied wiring (OpenRouter's endpoint + key, Ollama's local
//! server, OpenCode's ACP command).

use harness::{
    AcpHarness, ApiKey, Claude, Codex, Harness, Listing, OpenHarness, OpenHarnessConfig,
    Readiness, Registry, ToolServer,
};
use serde::Serialize;

use crate::harness::custom::CustomAgentKind;

fn openrouter(secrets: Secrets) -> OpenHarness {
    OpenHarness::custom(OpenHarnessConfig {
        id: "openrouter".to_owned(),
        display_name: "OpenRouter".to_owned(),
        base_url: "https://openrouter.ai/api".to_owned(),
        // The key is handed over as a value, not exported. An environment
        // variable is inherited by every child the agent spawns — the `bash`
        // tool among them — which would let the model read the very secret the
        // encrypted store exists to protect. `ApiKey` also carries "needed but
        // absent" in the same field, so Settings still offers the slot when the
        // vault has nothing yet, and the two cannot contradict each other.
        api_key: secrets.resolve("openrouter"),
        ..Default::default()
    })
    .with_models_dev("openrouter")
}

/// The non-built-in providers, also the set whose keys are exported to the env at
/// boot (built-ins are exported per-run — a boot keychain read on a re-signed
/// build can block on a permission prompt).
pub(crate) fn extra_harnesses(secrets: Secrets) -> Vec<Box<dyn Harness>> {
    vec![
        Box::new(OpenHarness::ollama()),
        Box::new(openrouter(secrets)),
        Box::new(AcpHarness::opencode()),
    ]
}

/// Compose's full harness set as one registry. Registration order **is** the
/// display + default-preference order: the first available harness here is the
/// recommended default, so reordering this list reorders the picker and the
/// auto-pick. The single source for resolution, the catalog, and discovery.
/// Whether building a harness should resolve the API key it would run with.
///
/// Listing agents does not need one. `credentialRequired` is a capability —
/// "does this agent take a key" — not a report of what is stored, and the
/// picker asks for stored state separately. Reading keys anyway meant OPENING
/// the app touched the keychain, which on a machine whose keychain guards the
/// item is a modal password prompt before the user has asked for anything.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Secrets {
    /// Running: the harness needs the key it will authenticate with.
    Resolve,
    /// Listing: identity and capability only.
    Skip,
}

impl Secrets {
    /// Public twin of [`Self::resolve`], for the custom-agent builder.
    pub fn resolve_for(self, provider_id: &str) -> ApiKey {
        self.resolve(provider_id)
    }

    fn resolve(self, provider_id: &str) -> ApiKey {
        match self {
            Self::Resolve => crate::harness::credentials::secret_for(provider_id)
                .map_or(ApiKey::Required, ApiKey::Value),
            // "Needed, and this is not the question being asked."
            Self::Skip => ApiKey::Required,
        }
    }
}

fn compose_registry_with(secrets: Secrets, tools: Option<&ToolServer>) -> Registry {
    // Ollama (local, free, private) leads — the local-first pick for this app;
    // the first *available* harness here is the recommended auto-pick default.
    let mut registry = Registry::new()
        .register(serving(OpenHarness::ollama(), tools, OpenHarness::with_tool_server))
        .register(serving(Claude::new(), tools, Claude::with_tool_server))
        .register(Codex::new())
        .register(serving(openrouter(secrets), tools, OpenHarness::with_tool_server))
        .register(AcpHarness::opencode());
    // User-registered agents rank after the built-in providers.
    for harness in crate::harness::custom::custom_agent_store().build_harnesses(secrets, tools) {
        registry = registry.register_boxed(harness);
    }
    registry
}

pub fn compose_harness_by_id(id: &str) -> Option<Box<dyn Harness>> {
    compose_harness_by_id_with(id, Secrets::Resolve)
}

/// The harness a run uses, offered `tools` if it can serve them.
pub fn compose_harness_for_run(id: &str, tools: &ToolServer) -> Option<Box<dyn Harness>> {
    compose_registry_with(Secrets::Resolve, Some(tools)).into_by_id(id)
}

/// `harness` with `tools` attached by `attach`, when there are any.
fn serving<H>(harness: H, tools: Option<&ToolServer>, attach: fn(H, ToolServer) -> H) -> H {
    match tools {
        Some(tools) => attach(harness, tools.clone()),
        None => harness,
    }
}

pub fn compose_harness_by_id_with(id: &str, secrets: Secrets) -> Option<Box<dyn Harness>> {
    compose_registry_with(secrets, None).into_by_id(id)
}

/// The registry's own listing shape — identity plus capability per agent.
///
/// agent-harness keeps the two apart on the trait (identity is asked once,
/// capability constantly) and rejoins them in `Listing` precisely because a
/// picker needs both for every row. Compose has nothing to add, so it passes
/// that through rather than defining a near-copy; the front end flattens it in
/// its own IPC client.
pub fn compose_harness_catalog() -> Vec<Listing> {
    compose_registry_with(Secrets::Skip, None).catalog()
}

/// The built-in agent's providers, and whether each is served from this machine.
/// Kept beside the constructors above, which is what it describes: both are
/// `OpenHarness`, so picking between them changes only a base URL.
const BUILT_IN_PROVIDERS: &[(&str, bool)] = &[("ollama", true), ("openrouter", false)];

/// What an entry is, from the product's point of view.
///
/// Present when the entry is the built-in agent pointed at an OpenAI-compatible
/// endpoint — same loop, same tools, different base URL — and absent when the
/// entry is a standalone agent that runs the work itself. That distinction is
/// Compose's, not the registry's, and it cannot be read off an id: a
/// user-registered endpoint gets an opaque `custom:<uuid>`, so guessing from the
/// id filed every one of them under the wrong heading.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    /// Served from this machine — the one thing about a provider worth
    /// permanent screen space: local means free, private and offline.
    pub local: bool,
}

/// Compose's catalog entry: the registry's listing plus what only Compose knows.
/// `Listing` is flattened, so the wire shape stays `{manifest, capabilities}`
/// with `provider` beside them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    #[serde(flatten)]
    pub listing: Listing,
    pub provider: Option<ProviderInfo>,
}

/// Whether a URL names this machine. Only the literal loopback forms — a
/// hostname that merely resolves to 127.0.0.1 is somebody's deliberate alias
/// and not worth a DNS lookup on every catalog read.
fn is_loopback(base_url: &str) -> bool {
    let host = base_url
        .split("://")
        .nth(1)
        .unwrap_or(base_url)
        .split('/')
        .next()
        .unwrap_or_default();
    let host = host.rsplit_once(':').map_or(host, |(name, _port)| name);
    matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]" | "::1")
}

/// Classify one catalog id. Built-ins are listed above; a user-registered
/// endpoint is a provider too, and its locality comes from the URL it was
/// registered with.
fn provider_for(id: &str) -> Option<ProviderInfo> {
    if let Some((_, local)) = BUILT_IN_PROVIDERS.iter().find(|(known, _)| *known == id) {
        return Some(ProviderInfo { local: *local });
    }
    let records = crate::harness::custom::custom_agent_store().list().ok()?;
    match &records.iter().find(|record| record.id == id)?.kind {
        CustomAgentKind::OpenAiCompatible { base_url, .. } => {
            Some(ProviderInfo { local: is_loopback(base_url) })
        }
        // An ACP command is somebody else's agent, not an endpoint we drive.
        CustomAgentKind::Acp { .. } => None,
    }
}

/// The catalog the front end renders, each entry classified.
pub fn compose_catalog_entries() -> Vec<CatalogEntry> {
    compose_harness_catalog()
        .into_iter()
        .map(|listing| {
            let provider = provider_for(&listing.manifest.id);
            CatalogEntry { listing, provider }
        })
        .collect()
}

/// Readiness of every registered harness — "what's actually on this machine."
///
/// Probes every harness CONCURRENTLY: each `readiness()` may shell out to a CLI
/// (~1s), so the registry's serial `discover()` makes the picker's "checking…"
/// state drag for several seconds across the full set. Each thread rebuilds its
/// own harness (cheap struct construction) so no `Box<dyn Harness>` crosses a
/// thread boundary — only the id goes in and the readiness comes out.
pub fn compose_discover() -> Vec<Readiness> {
    let handles: Vec<_> = compose_harness_catalog()
        .into_iter()
        .map(|entry| {
            let id = entry.manifest.id;
            std::thread::spawn(move || compose_harness_by_id(&id).map(|harness| harness.readiness()))
        })
        .collect();
    handles
        .into_iter()
        .filter_map(|handle| handle.join().ok().flatten())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loopback endpoint is this machine, whatever port or scheme.
    #[test]
    fn loopback_forms_read_as_local() {
        for url in [
            "http://localhost:11434",
            "http://127.0.0.1:1234",
            "http://localhost:8080/v1",
            "http://[::1]:1234",
            "http://0.0.0.0:5000",
        ] {
            assert!(is_loopback(url), "{url} is this machine");
        }
    }

    #[test]
    fn a_remote_endpoint_is_not_local() {
        for url in [
            "https://openrouter.ai/api",
            "https://api.openai.com/v1",
            // The trap worth naming: a host whose NAME contains "localhost".
            "https://localhost.example.com/v1",
            "http://192.168.1.50:11434",
        ] {
            assert!(!is_loopback(url), "{url} is somewhere else");
        }
    }

    /// Every id named as a built-in provider must actually be registered —
    /// otherwise a rename silently drops it out of the Compose group.
    #[test]
    fn built_in_provider_ids_all_exist() {
        let catalog = compose_harness_catalog();
        for (id, _) in BUILT_IN_PROVIDERS {
            assert!(
                catalog.iter().any(|entry| entry.manifest.id == *id),
                "{id} is named a provider but is not registered"
            );
        }
    }

    #[test]
    fn built_ins_are_classified_and_agents_are_not() {
        assert_eq!(provider_for("ollama"), Some(ProviderInfo { local: true }));
        assert_eq!(provider_for("openrouter"), Some(ProviderInfo { local: false }));
        assert_eq!(provider_for("claude"), None);
        assert_eq!(provider_for("opencode"), None);
    }

    /// The wire contract the front end groups on.
    #[test]
    fn every_catalog_entry_carries_its_classification() {
        let entries = compose_catalog_entries();
        let json = serde_json::to_value(&entries).expect("serialize");
        let first = &json.as_array().expect("array")[0];
        assert!(first.get("manifest").is_some(), "manifest must survive the flatten");
        assert!(first.get("capabilities").is_some(), "capabilities must survive the flatten");
        assert!(first.get("provider").is_some(), "provider must be present, even as null");
    }

    /// The `harness_list` payload, as the front end receives it.
    ///
    /// This is the contract that broke silently: agent-harness split identity
    /// from capability and renamed the capability fields, and nothing here
    /// noticed until the crate stopped compiling. A shape test fails on the
    /// rename that matters — one the compiler would have accepted, because
    /// serde is happy to emit any field name at all.
    #[test]
    fn the_catalog_crosses_to_the_front_end_in_the_shape_it_reads() {
        let catalog = compose_harness_catalog();
        assert!(!catalog.is_empty(), "Compose registers agents");

        let wire = serde_json::to_value(&catalog).expect("the catalog serializes");
        let first = &wire[0];

        // Identity and capability arrive as two objects; `harnessClient.ts`
        // flattens them. Renaming either key breaks the picker with no
        // compile error anywhere.
        let manifest = first.get("manifest").expect("manifest object");
        let capabilities = first.get("capabilities").expect("capabilities object");

        for key in ["id", "displayName", "description", "installHint"] {
            assert!(manifest.get(key).is_some(), "manifest.{key} missing from {manifest}");
        }
        for key in [
            "credentialRequired",
            "previewsEdits",
            "models",
            "customModel",
            "effort",
            "maxTurns",
            "login",
            "customInstructions",
        ] {
            assert!(
                capabilities.get(key).is_some(),
                "capabilities.{key} missing from {capabilities}",
            );
        }
    }

    #[test]
    fn every_registered_agent_can_be_built_by_its_own_id() {
        // `compose_discover` spawns a thread per id and rebuilds the harness
        // there, so an id the registry lists but cannot resolve silently drops
        // that agent from the picker rather than failing.
        for entry in compose_harness_catalog() {
            let id = entry.manifest.id;
            assert!(compose_harness_by_id(&id).is_some(), "{id} listed but not resolvable");
        }
    }
}
