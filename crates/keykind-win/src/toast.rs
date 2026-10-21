//! Windows notifications with buttons (toasts), for updates. Windows only shows them for an app it knows: the Start
//! menu entry the installer creates carries Keykind's app ID ([`APP_ID`], installer/keykind.iss). A portable or
//! development copy has none, so the caller falls back to a tray balloon.
//!
//! A click on "Jetzt installieren" arrives as the toast's Activated event on a background thread; links ("Was ist
//! neu?", a click on the toast itself) are opened by Windows without Keykind.

use windows::core::{IInspectable, Interface, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};

/// Keykind's AppUserModelID; the installer gives the Start menu entry the same
pub const APP_ID: &str = "Keykind";

/// What a toast says and offers
pub struct Toast<'a> {
    pub title: &'a str,
    pub text: Option<&'a str>,
    /// The labels for installing now and for later; installing calls `on_install` in [`show`]
    pub install: Option<(&'a str, &'a str)>,
    /// A web page (https only) and the label of its button. A click on the toast itself opens it too.
    pub page: Option<(&'a str, &'a str)>,
}

/// Shows the toast. `None` when Windows won't show it (no Start menu entry with Keykind's app ID, or notifications
/// are off for Keykind). The toast must be kept as long as its buttons should work.
pub fn show(toast: &Toast, on_install: impl Fn() + Send + 'static) -> Option<ToastNotification> {
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID)).ok()?;
    if notifier.Setting().ok()? != NotificationSetting::Enabled {
        return None;
    }
    let document = XmlDocument::new().ok()?;
    document.LoadXml(&HSTRING::from(xml(toast))).ok()?;
    let notification = ToastNotification::CreateToastNotification(&document).ok()?;
    if toast.install.is_some() {
        let handler = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
            let arguments = args.as_ref().and_then(|args| args.cast::<ToastActivatedEventArgs>().ok()).and_then(|args| args.Arguments().ok());
            if arguments.is_some_and(|arguments| arguments == "install") {
                on_install();
            }
            Ok(())
        });
        notification.Activated(&handler).ok()?;
    }
    notifier.Show(&notification).ok()?;
    Some(notification)
}

/// The toast's content (Windows' toast schema)
fn xml(toast: &Toast) -> String {
    let page = toast.page.filter(|(url, _)| url.starts_with("https://"));
    let mut xml = match page {
        Some((url, _)) => format!("<toast activationType='protocol' launch='{}'>", escape(url)),
        None => "<toast>".to_string(),
    };
    xml += &format!("<visual><binding template='ToastGeneric'><text>{}</text>", escape(toast.title));
    if let Some(text) = toast.text {
        xml += &format!("<text>{}</text>", escape(text));
    }
    xml += "</binding></visual>";
    let mut actions = String::new();
    if let Some((install, later)) = toast.install {
        actions += &format!("<action content='{}' arguments='install'/>", escape(install));
        actions += &format!("<action content='{}' arguments='dismiss' activationType='system'/>", escape(later));
    }
    if let Some((url, label)) = page {
        actions += &format!("<action content='{}' arguments='{}' activationType='protocol'/>", escape(label), escape(url));
    }
    if !actions.is_empty() {
        xml += &format!("<actions>{actions}</actions>");
    }
    xml + "</toast>"
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_escaping() {
        let toast = Toast {
            title: "Keykind 1.1 ist da",
            text: Some("Das Update ist bereit. <Keykind> startet neu."),
            install: Some(("Jetzt installieren", "Später")),
            page: Some(("https://example.org/?a=1&b='2'", "Was ist neu?")),
        };
        let xml = xml(&toast);
        assert!(xml.starts_with("<toast activationType='protocol' launch='https://example.org/?a=1&amp;b=&apos;2&apos;'>"));
        assert!(xml.contains("<text>Das Update ist bereit. &lt;Keykind&gt; startet neu.</text>"));
        assert!(xml.contains("<action content='Jetzt installieren' arguments='install'/><action content='Später' arguments='dismiss' activationType='system'/>"));
        let plain = super::xml(&Toast { title: "t", text: None, install: None, page: Some(("http://insecure", "x")) });
        assert_eq!(plain, "<toast><visual><binding template='ToastGeneric'><text>t</text></binding></visual></toast>");
    }
}
