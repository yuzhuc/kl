# kl-provider

Provider-neutral chat types, per-model routing and the native protocol
adapters. The agent never branches on provider names or wire protocols.

## Responsibilities

- Define neutral chat types: `ChatRequest`, `ChatMessage`, `ContentPart`,
  `ToolDefinition`, `ChatEvent`, `ChatOutcome`, `Usage` and streaming errors.
- Provide `Protocol` (`openai-chat`, `anthropic`, `openai-responses`,
  `scripted`, `plugin`) and the `ProtocolAdapter`/`Provider` traits.
- Ship the native adapters `OpenAiChatAdapter`, `AnthropicAdapter`,
  `OpenAiResponsesAdapter`, the test `ScriptedProvider` and `ProviderRouter`.
- Look up built-in model metadata and reasoning tiers through
  `ModelCatalogEntry` and `lookup_model`.
- Resolve end-to-end `ModelCapabilities` per route from the protocol adapter,
  built-in model catalog and optional full model override. `ProviderRouter::list`
  returns the supported capability names for Core and CLI/TUI projection.
- Advertise hosted `web_search` only for native OpenAI Responses routes; serialize
  `{"type":"web_search","external_web_access":true}` when the Agent opts in,
  while OpenAI Chat and Anthropic reject the neutral flag explicitly.
- Project Responses streaming `web_search_call` output items into neutral
  `ChatEvent::WebSearch` lifecycle events, extracting search queries, opened
  URLs or find-in-page targets while keeping the final answer text.
- Carry optional JSON Schema output requests; OpenAI Chat and Responses map
  them to native `json_schema` response formats, while Anthropic rejects native
  schema requests.
- Serialize optional `prompt_cache_key` values for OpenAI Chat/Responses; the
  Anthropic adapter rejects native prompt-cache keys. Per-turn `prompt_cache_ttl`
  values are serialized as Responses `prompt_cache_options.ttl` (`30m`/`12h`),
  while OpenAI Chat and Anthropic reject them explicitly.
- Map reasoning summary and verbosity controls to OpenAI Responses
  (`reasoning.summary` and `text.verbosity`) and Chat Completions (`verbosity`);
  unsupported protocols reject them explicitly.
- Serialize tool-result images through each protocol's native tool-result
  content shape (Responses input items, Anthropic tool result blocks, and OpenAI
  Chat tool text followed by an image user message).
- Carry cancellation through `CancellationToken`.

## Boundaries

- No policy, approval, sandbox or session state.
- No retry loop; transient retry lives in `kl-agent`.
- Plugin providers are adapted by `kl-plugin-host`, not implemented here.

## Tests

`cargo test -p kl-provider`; `tests/http_stream.rs` covers streamed response
parsing against a local HTTP server.

## Related

- [`../kl-agent/README.md`](../kl-agent/README.md) — the consumer of these types
- [`../kl-plugin-host/README.md`](../kl-plugin-host/README.md) — plugin provider adapter
