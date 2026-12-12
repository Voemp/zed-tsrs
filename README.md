# zed-tsrs: Rust-based TypeScript 7 Language Server for Zed

A Zed editor extension integrating [`tsrs`](https://github.com/oxc-project/tsrs) — the Rust port of the TypeScript 7 compiler and language server (incubated under [Oxc](https://oxc.rs)), modeled after the official [`zed-extensions/tsgo`](https://github.com/zed-extensions/tsgo) extension.

## Features

- Automatically installs and updates the [`tsrs`](https://www.npmjs.com/package/tsrs) npm package and launches its native platform binary directly (`--lsp --stdio`) without Node.js wrapper overhead.
- Supports macOS (`arm64`, `x64`), Windows (`x64`, `arm64`), and Linux (`x64`/`arm64`, both `gnu` and `musl`).
- Supports `TypeScript`, `TSX`, `JavaScript`, `JSX`, and `Vue.js` (via TypeScript 7.1+ Content Mappers).
- Supports pinning `package_version`, toggling `tsrs` fast mode (`TSRS_FAST=1`), and using a custom local `tsrs` binary via `binary.path`.
- Configures sensible defaults for Inlay Hints and References/Implementations Code Lens.

## Installation

### Local Dev Extension

1. Ensure the `wasm32-wasip2` Rust target is installed:
   ```sh
   rustup target add wasm32-wasip2
   ```
2. Open Zed and run **`zed: extensions`** from the Command Palette.
3. Click **Install Dev Extension** and select this repository directory.

## Configuration

### Basic Setup

Enable `tsrs-ls` as your TypeScript/JavaScript language server in Zed's `settings.json`:

```jsonc
{
  "languages": {
    "TypeScript": {
      "language_servers": [
        "tsrs-ls",
        "!vtsls",
        "!typescript-language-server",
        "!typescript-ls",
        "..."
      ]
    },
    "TSX": {
      "language_servers": [
        "tsrs-ls",
        "!vtsls",
        "!typescript-language-server",
        "!typescript-ls",
        "..."
      ]
    },
    "JavaScript": {
      "language_servers": [
        "tsrs-ls",
        "!vtsls",
        "!typescript-language-server",
        "!typescript-ls",
        "..."
      ]
    },
    "JSX": {
      "language_servers": [
        "tsrs-ls",
        "!vtsls",
        "!typescript-language-server",
        "!typescript-ls",
        "..."
      ]
    }
  }
}
```

You can also run `tsrs-ls` alongside `vtsls` so Zed uses `tsrs-ls` first and falls back to `vtsls` for any unsupported features:

```jsonc
{
  "languages": {
    "TypeScript": {
      "language_servers": [
        "tsrs-ls",
        "vtsls",
        "!typescript-language-server",
        "..."
      ]
    },
    "TSX": {
      "language_servers": [
        "tsrs-ls",
        "vtsls",
        "!typescript-language-server",
        "..."
      ]
    }
  }
}
```

### Vue Support (TypeScript 7.1+ Content Mappers)

`tsrs` includes TypeScript 7.1's native Content Mappers support, allowing `tsrs-ls` to type-check `.vue` single-file components when your project configures a Vue content mapper (such as `@vue/content-mapper`) in `tsconfig.json`.

1. Install Zed's official **Vue** extension for `.vue` language registration and Tree-sitter syntax highlighting.
2. Enable `tsrs-ls` for `"Vue.js"` and set `"runExternalCode": true` in `initialization_options` (required for `tsrs` to spawn workspace content mappers):

```jsonc
{
  "languages": {
    "Vue.js": {
      "language_servers": [
        "tsrs-ls",
        "!vue-language-server",
        "..."
      ]
    }
  },
  "lsp": {
    "tsrs-ls": {
      "initialization_options": {
        "runExternalCode": true
      }
    }
  }
}
```

> **Note:** For traditional Vue projects that do not configure a TypeScript 7.1+ content mapper, keep `vue-language-server` enabled for `"Vue.js"` and use `tsrs-ls` for `TypeScript` / `TSX` / `JavaScript` / `JSX`.

### Advanced Configuration

#### Pinning a Package Version

By default, the extension installs and uses the `latest` version of the `tsrs` npm package. To pin a specific version:

```json
{
  "lsp": {
    "tsrs-ls": {
      "settings": {
        "package_version": "7.1.0-rc.3"
      }
    }
  }
}
```

#### Enabling Fast Mode (`TSRS_FAST=1`)

`tsrs --lsp` enables lazy members, canonical checker history, and additional checker caches when `TSRS_FAST=1` is set in the environment. You can enable it directly via `settings.fast`:

```json
{
  "lsp": {
    "tsrs-ls": {
      "settings": {
        "fast": true
      }
    }
  }
}
```

#### Using a Custom Local `tsrs` Binary

To use a locally compiled or project-installed `tsrs` binary instead of the extension-managed npm package:

```json
{
  "lsp": {
    "tsrs-ls": {
      "binary": {
        "path": "/path/to/tsrs",
        "arguments": ["--lsp", "--stdio"],
        "env": {
          "TSRS_FAST": "1"
        }
      }
    }
  }
}
```

#### Inlay Hints

The extension enables inlay hints defaults for both `typescript` and `javascript`. Enable Zed's `inlay_hints` setting to display them:

```json
{
  "inlay_hints": {
    "enabled": true
  }
}
```

You can override individual inlay hint options under `lsp.tsrs-ls.settings.typescript.inlayHints` (or `javascript.inlayHints`):

```json
{
  "lsp": {
    "tsrs-ls": {
      "settings": {
        "typescript": {
          "inlayHints": {
            "parameterNames": {
              "enabled": "none"
            },
            "parameterTypes": {
              "enabled": false
            },
            "variableTypes": {
              "enabled": false
            },
            "propertyDeclarationTypes": {
              "enabled": false
            },
            "functionLikeReturnTypes": {
              "enabled": false
            },
            "enumMemberValues": {
              "enabled": false
            }
          }
        }
      }
    }
  }
}
```

#### Code Lens

References and implementations code lenses are enabled by default. Enable Zed's `code_lens` setting to display them:

```json
{
  "code_lens": "on"
}
```

To disable or customize them:

```json
{
  "lsp": {
    "tsrs-ls": {
      "settings": {
        "typescript": {
          "implementationsCodeLens": {
            "enabled": false
          },
          "referencesCodeLens": {
            "enabled": false
          }
        }
      }
    }
  }
}
```

## License

Apache-2.0. See [LICENSE](./LICENSE).
