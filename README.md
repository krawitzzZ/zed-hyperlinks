# Hyperlinks (Zed extension)

Automatically turn text into clickable links based on regex patterns, inspired by
the VS Code extension [dlevs/vscode-pattern-links](https://github.com/dlevs/vscode-pattern-links).

For example, turn `ISSUE-123` into a link to your issue tracker, or `#42` into a
link to a GitHub issue.

## How it works

Zed renders links returned by language servers via the LSP `textDocument/documentLink`
request (supported by Zed since mid-2026, enabled by default). This extension runs a
small language server that scans open documents for your configured regex rules and
returns a link for each match.

The language server lives in a separate repository,
[krawitzzZ/zed-hyperlinks-server](https://github.com/krawitzzZ/zed-hyperlinks-server),
and is published as a GitHub release asset (`main.js`). On first use the extension
downloads the pinned server version and caches it locally, then runs it with Zed's
bundled Node. When the extension bumps its pinned server version, the new server is
downloaded automatically and the previously cached version is removed.

Cmd-click (macOS) / Ctrl-click (Linux/Windows) a match to open the link.

## Requirements

- A recent version of Zed with LSP document link support.
- Network access on first use (to download the language server); afterwards it is cached.

## Installation (dev extension)

1. Clone this repository.
2. In Zed, open the command palette and run `zed: install dev extension`
   (or use the `Install Dev Extension` button on the Extensions page), then select
   this directory.

Zed compiles the Rust/WASM part automatically.

## Configuration

There is no per-extension settings UI in Zed, so rules are configured through the
language server's settings in your `settings.json`, under the `hyperlinkRules` array:

```json
{
  "lsp": {
    "hyperlinks": {
      "settings": {
        "hyperlinkRules": [
          {
            "linkPattern": "ISSUE-\\d+",
            "linkTarget": "https://myorg.atlassian.net/browse/$0"
          },
          {
            "linkPattern": "#(\\d+)",
            "linkTarget": "https://github.com/my-org/my-repo/issues/$1",
            "languages": ["markdown", "plaintext"]
          }
        ]
      }
    }
  }
}
```

### Rule fields

| Field              | Required | Description                                                                                                                              |
| ------------------ | -------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `linkPattern`      | yes      | A regular expression used to find text to turn into links, e.g. `ISSUE-\\d+`.                                                             |
| `linkTarget`       | yes      | The link template. `$0` is the whole match, `$1`, `$2`, ... are capture groups. Use `\$` for a literal `$`.                              |
| `linkPatternFlags` | no       | Extra JavaScript regex flags, e.g. `i` (case-insensitive) or `s` (dot matches newlines). The `g` flag is always applied.                 |
| `languages`        | no       | List of LSP `languageId` strings to restrict the rule to (e.g. `["markdown", "plaintext"]`). If omitted/empty, the rule applies to all. |

## Supported languages

Zed requires extension language servers to declare the languages they attach to
(there is no "all files" wildcard). The languages are enumerated in
[`extension.toml`](extension.toml) and currently cover Plain Text, Markdown, and a
range of common programming languages. Add more entries there if you need others.

## License

[MIT](LICENSE)
