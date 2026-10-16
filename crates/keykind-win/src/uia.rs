//! Screen reader support for the on-screen keyboard through UI Automation (Narrator, NVDA, JAWS).
//!
//! The keyboard window is a fragment root, and every drawn key is a fragment with its spoken name, its finger zone as
//! description and whether its modifier is held. Screen readers explore the keys by mouse, touch or their own
//! navigation; the OSK itself never takes the focus. Layer changes are announced. All calls arrive on the UI thread
//! (`UseComThreading`), where the keys are read from the last drawn frame.

#![allow(non_upper_case_globals, reason = "Windows SDK constant names used as match patterns")]

use windows::core::{implement, Error, Result, BOOL, BSTR, PCWSTR};
use windows_core::IUnknownImpl;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    IInvokeProvider, IInvokeProvider_Impl, IValueProvider, IValueProvider_Impl, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IRawElementProviderFragmentRoot_Impl,
    IRawElementProviderFragment_Impl, IRawElementProviderSimple, IRawElementProviderSimple_Impl, NavigateDirection,
    NavigateDirection_FirstChild, NavigateDirection_LastChild, NavigateDirection_NextSibling, NavigateDirection_Parent,
    NavigateDirection_PreviousSibling, NotificationKind_Other, NotificationProcessing_MostRecent, ProviderOptions,
    ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading, UiaAppendRuntimeId, UiaClientsAreListening,
    UiaHostProviderFromHwnd, UiaRaiseAutomationEvent, UiaRaiseNotificationEvent, UiaRect, UIA_AutomationFocusChangedEventId,
    UIA_EditControlTypeId, UIA_HasKeyboardFocusPropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ValuePatternId, UIA_ValueValuePropertyId, UIA_AutomationIdPropertyId, UIA_ButtonControlTypeId,
    UIA_ControlTypePropertyId, UIA_FullDescriptionPropertyId, UIA_InvokePatternId, UIA_IsContentElementPropertyId,
    UIA_IsControlElementPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_ItemStatusPropertyId,
    UIA_NamePropertyId, UIA_PaneControlTypeId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
};

/// What a screen reader learns about one key
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibleKey {
    /// Stable per physical key, e.g. "key-1E"
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: String,
    /// Bounds in client pixels
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// Can be pressed through the invoke pattern (flyout controls, the keyboard's buttons), not just read (keys)
    pub invokable: bool,
    /// A text field's content: the element is an edit control with the value pattern (the flyout's search field)
    pub value: Option<String>,
}

/// The elements of the last drawn frame and the window's name, read by the providers
pub struct AccessibleState {
    pub name: String,
    pub keys: Vec<AccessibleKey>,
    /// Presses an invokable element; called with the element's index
    pub invoke: Option<fn(usize)>,
    /// The elements take the keyboard focus (the flyout; the OSK never does), and which one has it
    pub keyboard: bool,
    pub focus: Option<usize>,
    /// Sets a text field's content for a screen reader; called with the element's index
    pub set_value: Option<fn(usize, String)>,
}

/// Reads the keyboard's current accessible state. Provided by the OSK module.
type StateSource = fn() -> Option<AccessibleState>;

// ─── Root ──────────────────────────────────────────────────────────────────────

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
pub struct Root {
    hwnd: HWND,
    state: StateSource,
}

impl Root {
    pub fn create(hwnd: HWND, state: StateSource) -> IRawElementProviderSimple {
        Root { hwnd, state }.into()
    }

    fn key(&self, index: usize) -> IRawElementProviderFragment {
        Key { hwnd: self.hwnd, index, state: self.state }.into()
    }

    fn key_count(&self) -> usize {
        (self.state)().map_or(0, |state| state.keys.len())
    }
}

/// Returns S_OK with no object, which UI Automation expects at the ends of navigation
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn options() -> Result<ProviderOptions> {
    Ok(ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0))
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        options()
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<windows::core::IUnknown> {
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_NamePropertyId => VARIANT::from((self.state)().map(|state| state.name).unwrap_or_default().as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: our own window
        unsafe { UiaHostProviderFromHwnd(self.hwnd) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let count = self.key_count();
        match direction {
            NavigateDirection_FirstChild if count > 0 => Ok(self.key(0)),
            NavigateDirection_LastChild if count > 0 => Ok(self.key(count - 1)),
            _ => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The host window provides the root's id
        none()
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        // The host window provides the root's bounds
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        none()
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let origin = client_origin(self.hwnd);
        let Some(state) = (self.state)() else { return none() };
        let (x, y) = (x as f32 - origin.0, y as f32 - origin.1);
        match state.keys.iter().position(|k| x >= k.left && x < k.left + k.width && y >= k.top && y < k.top + k.height) {
            Some(index) => Ok(self.key(index)),
            None => none(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match (self.state)().and_then(|state| state.focus) {
            Some(index) => Ok(self.key(index)),
            None => none(),
        }
    }
}

// ─── Keys ──────────────────────────────────────────────────────────────────────

#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct Key {
    hwnd: HWND,
    index: usize,
    state: StateSource,
}

impl Key_Impl {
    fn data(&self) -> Option<AccessibleKey> {
        (self.state)().and_then(|state| state.keys.get(self.index).cloned())
    }

    fn root(&self) -> Root {
        Root { hwnd: self.hwnd, state: self.state }
    }
}

impl IRawElementProviderSimple_Impl for Key_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        options()
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<windows::core::IUnknown> {
        let invoke = (self.state)().and_then(|state| state.invoke.filter(|_| state.keys.get(self.index).is_some_and(|key| key.invokable)));
        match (pattern, invoke) {
            (UIA_InvokePatternId, Some(invoke)) => Ok(Invoker { index: self.index, invoke }.into()),
            (UIA_ValuePatternId, _) if self.data().is_some_and(|key| key.value.is_some()) => Ok(ValueField { index: self.index, state: self.state }.into()),
            _ => none(),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Some(state) = (self.state)() else { return Ok(VARIANT::default()) };
        let Some(key) = state.keys.get(self.index).cloned() else { return Ok(VARIANT::default()) };
        Ok(match property {
            UIA_NamePropertyId => VARIANT::from(key.name.as_str()),
            UIA_FullDescriptionPropertyId => VARIANT::from(key.description.as_str()),
            UIA_ItemStatusPropertyId => VARIANT::from(key.status.as_str()),
            UIA_AutomationIdPropertyId => VARIANT::from(key.id.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(if key.value.is_some() { UIA_EditControlTypeId.0 } else { UIA_ButtonControlTypeId.0 }),
            UIA_ValueValuePropertyId => VARIANT::from(key.value.as_deref().unwrap_or_default()),
            UIA_ValueIsReadOnlyPropertyId => VARIANT::from(key.value.is_none()),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(state.keyboard),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(state.focus == Some(self.index)),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Key_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let root = self.root();
        let count = root.key_count();
        match direction {
            NavigateDirection_Parent => Ok(IRawElementProviderFragment::from(root)),
            NavigateDirection_NextSibling if self.index + 1 < count => Ok(root.key(self.index + 1)),
            NavigateDirection_PreviousSibling if self.index > 0 => Ok(root.key(self.index - 1)),
            _ => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // UiaAppendRuntimeId plus a number unique within the window
        let parts = [UiaAppendRuntimeId as i32, self.index as i32 + 1];
        // SAFETY: a vector of two VT_I4 elements, filled within its bounds
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, parts.len() as u32);
            if array.is_null() {
                return Err(Error::from_hresult(windows::Win32::Foundation::E_OUTOFMEMORY));
            }
            for (i, part) in parts.iter().enumerate() {
                SafeArrayPutElement(array, &(i as i32), (part as *const i32).cast())?;
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let Some(key) = self.data() else { return Ok(UiaRect::default()) };
        let origin = client_origin(self.hwnd);
        Ok(UiaRect {
            left: f64::from(origin.0 + key.left),
            top: f64::from(origin.1 + key.top),
            width: f64::from(key.width),
            height: f64::from(key.height),
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        none()
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.root().into())
    }
}

/// Presses an element for a screen reader
#[implement(IInvokeProvider)]
struct Invoker {
    index: usize,
    invoke: fn(usize),
}

impl IInvokeProvider_Impl for Invoker_Impl {
    fn Invoke(&self) -> Result<()> {
        (self.invoke)(self.index);
        Ok(())
    }
}

/// A text field's content for a screen reader
#[implement(IValueProvider)]
struct ValueField {
    index: usize,
    state: StateSource,
}

impl IValueProvider_Impl for ValueField_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        // SAFETY: UI Automation passes a valid string
        let value = unsafe { value.to_string() }.unwrap_or_default();
        if let Some(set) = (self.state)().and_then(|state| state.set_value) {
            set(self.index, value);
        }
        Ok(())
    }

    fn Value(&self) -> Result<BSTR> {
        let value = (self.state)().and_then(|state| state.keys.get(self.index).and_then(|key| key.value.clone()));
        Ok(BSTR::from(value.unwrap_or_default()))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

/// Tells screen readers that the keyboard focus moved to the element with this index
pub fn focus_changed(hwnd: HWND, state: StateSource, index: usize) {
    // SAFETY: plain FFI calls with a valid provider
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let key: IRawElementProviderSimple = Key { hwnd, index, state }.into();
            let _ = UiaRaiseAutomationEvent(&key, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Screen position of the window's client area
fn client_origin(hwnd: HWND) -> (f32, f32) {
    let mut point = POINT::default();
    // SAFETY: our own window
    let _ = unsafe { ClientToScreen(hwnd, &mut point) };
    (point.x as f32, point.y as f32)
}

/// Tells screen readers about the new layer, e.g. "Ebene 3"
pub fn announce(root: &IRawElementProviderSimple, text: &str) {
    // SAFETY: plain FFI calls with a valid provider and strings
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let _ = UiaRaiseNotificationEvent(root, NotificationKind_Other, NotificationProcessing_MostRecent, &BSTR::from(text), &BSTR::from("keykind-layer"));
        }
    }
}
