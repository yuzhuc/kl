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
