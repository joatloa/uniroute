//! The page that shows the API reference.

// -------------------- Constants --------------------

/// The version is pinned, so that a new release cannot change what runs on the
/// application's origin. Updating it means updating the hash:
///
/// ```text
/// curl -s <url> | openssl dgst -sha384 -binary | openssl base64 -A
/// ```
const SCALAR_URL: &str =
    "https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.89.0/dist/browser/standalone.js";
const SCALAR_INTEGRITY: &str =
    "sha384-xe2T/vWpnA8/GyHv6E94/qAF/Ajwj9UzVI2Q5fRon0voFzu5RRIIc+3+XDsFp5zB";

// -------------------- Reference Script --------------------

/// The script that renders the reference page.
#[derive(Clone)]
pub(super) struct ReferenceScript {
    pub(super) url: String,
    pub(super) integrity: Option<String>,
}

impl Default for ReferenceScript {
    fn default() -> Self {
        Self {
            url: SCALAR_URL.to_owned(),
            integrity: Some(SCALAR_INTEGRITY.to_owned()),
        }
    }
}

// -------------------- Reference Page --------------------

/// Builds the page that loads Scalar, which fetches the OpenAPI document from
/// `spec_url`.
pub(super) fn reference_html(script: &ReferenceScript, spec_url: &str) -> String {
    // `<` could end the script element.
    let spec_url = serde_json::Value::from(spec_url)
        .to_string()
        .replace('<', "\\u003c");
    let url = escape_attribute(&script.url);
    let integrity = script
        .integrity
        .as_deref()
        .map_or_else(String::new, |hash| {
            format!(
                r#" integrity="{}" crossorigin="anonymous""#,
                escape_attribute(hash)
            )
        });

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>API Reference</title>
  <style>
    html, body {{
      margin: 0;
      min-height: 100%;
    }}
  </style>
</head>
<body>
  <div id="app"></div>

  <script src="{url}"{integrity}></script>
  <script>
    Scalar.createApiReference('#app', {{
      url: {spec_url}
    }});
  </script>
</body>
</html>"#
    )
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}
