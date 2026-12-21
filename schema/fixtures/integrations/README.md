# Integration v1 fixtures

Synthetic data only. Java and Rust boundary tests consume the same files.
`invalid-*` files must fail with `invalid_data`; all other JSON files must pass.
Times use Unix epoch milliseconds; all integers stay within 0..2^53-1.
Missing/null count is unknown, distinct from zero. Ready empty goals are valid.
Provider/source metadata is separate from snapshot data. Field selection uses one
source-specific top-level field (`count`, `followers`, `goals`, `events`); follower
and event arrays include identities and need their own explicit source grant.
The trusted store supplies current provider-authorized sources and independent
local/MCP field grants. A grant object received from MCP is never authority.
Text is plain data: controls/formats/surrogates are removed by the adapter's
sanitizer, and rejected at the wire boundary. Markup remains literal text.
The schema has no credential fields and rejects unknown fields at every level.
32768 UTF-8 bytes and Unicode-category checks are enforced by both loaders.
Native consent must work on TV or phone; this contract implements no consent UI.

`followers-markup-near-limit.json` contains 50 synthetic followers with 256
literal `<` characters each. JSON serialization preserves this inert text without
HTML-escape expansion in both Java and Rust; consumers render it as literal text,
never inject the JSON into HTML. Tests retain the 32768-byte UTF-8 output limit,
including rejection when the same bounded strings contain larger Unicode text.
