//! Platform glue: persistence, timers, file downloads.
//! Web uses localStorage; native (future desktop build) uses a JSON file.

use crate::model::Data;

const KEY: &str = "mono.data.v1";

pub fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::KEY;
    use wasm_bindgen::JsCast;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn load_raw() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }

    pub fn save_raw(s: &str) {
        if let Some(st) = storage() {
            let _ = st.set_item(KEY, s);
        }
    }

    pub async fn sleep_ms(ms: u32) {
        gloo_timers::future::TimeoutFuture::new(ms).await;
    }

    pub fn download(filename: &str, mime: &str, contents: &str) {
        let Some(win) = web_sys::window() else { return };
        let Some(doc) = win.document() else { return };
        let parts = js_sys::Array::new();
        parts.push(&wasm_bindgen::JsValue::from_str(contents));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(mime);
        let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts) else { return };
        let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
        if let Ok(el) = doc.create_element("a") {
            if let Ok(a) = el.dyn_into::<web_sys::HtmlAnchorElement>() {
                a.set_href(&url);
                a.set_download(filename);
                a.click();
            }
        }
        let _ = web_sys::Url::revoke_object_url(&url);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;

    fn data_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let dir = PathBuf::from(home).join("Library/Application Support/Mono");
        let _ = std::fs::create_dir_all(&dir);
        dir.join("data.json")
    }

    pub fn load_raw() -> Option<String> {
        std::fs::read_to_string(data_path()).ok()
    }

    pub fn save_raw(s: &str) {
        let p = data_path();
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }

    pub async fn sleep_ms(ms: u32) {
        tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
    }

    pub fn download(filename: &str, _mime: &str, contents: &str) {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let _ = std::fs::write(PathBuf::from(home).join("Downloads").join(filename), contents);
    }
}

pub use imp::{download, sleep_ms};

/// Current viewport width in CSS px (web only).
pub fn viewport_width() -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()?.inner_width().ok()?.as_f64()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

pub fn load() -> Option<Data> {
    let raw = imp::load_raw()?;
    serde_json::from_str(&raw).ok()
}

pub fn save(data: &Data) {
    if let Ok(s) = serde_json::to_string(data) {
        imp::save_raw(&s);
    }
}

/// Start dragging the native window (desktop build only; no-op on the web).
pub fn drag_window() {
    #[cfg(feature = "desktop")]
    dioxus::desktop::window().drag();
}
