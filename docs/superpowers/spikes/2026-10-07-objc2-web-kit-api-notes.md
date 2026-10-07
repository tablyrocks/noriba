# objc2-web-kit 0.3.2 API notes (v0.5.0 plan 3, Task 1)

Written 2026-10-07 from the generated sources in
`~/.cargo/registry/src/*/objc2-web-kit-0.3.2/src/generated/`, `objc2-foundation-0.3.2`,
`objc2-app-kit-0.3.2` and `objc2-quartz-core-0.3.2`. Every shape below was also
compiled (`cargo check -p noriba-gui`) and the creation calls were run once on
the Mac (class registration of the `define_class!` types, `WKWebView` creation,
`evaluateJavaScript`, `NSEvent` monitor): the full verified source is in the
last section. Task 3 / 4 / 5 / 7 implementers: copy from here, do not guess.

## 0. Cargo

`crates/noriba-gui/Cargo.toml` (macOS target section): `objc2-web-kit = "0.3.2"`.
Its default features enable `objc2-app-kit`, `block2`, `objc2-core-foundation`,
`objc2-javascript-core`, `objc2-security` and every `WK*` module. `noriba-gui`
already depends on `objc2-foundation` / `objc2-app-kit` / `objc2-quartz-core`
with DEFAULT features (all modules on), so NO extra feature is needed for:
`NSHTTPURLResponse` (module `NSURLResponse`), `NSURLRequest`, `NSData`, `NSError`,
`NSURLErrorDomain`, `NSJSONSerialization`, `NSKeyValueCoding`, `NSEvent`
(`addLocalMonitor...`), `CALayer` (`setCornerRadius`, `setMaskedCorners`,
`setOpaque`), `CACornerMask`. If a later task switches any of these crates to
`default-features = false`, it must add: foundation `NSURLResponse` `NSURLRequest`
`NSData` `NSError` `NSURL` `NSDictionary` `NSString` `NSJSONSerialization`
`NSKeyValueCoding` `NSNumber`; app-kit `NSEvent` `NSView` `block2`;
quartz-core `CALayer`.
`cargo tree -d` shows no duplicated objc2-family crate (objc2 0.6.4, block2
0.6.2, every `objc2-*` 0.3.2).

Thread rules: `WKWebView`, `WKWebViewConfiguration`, `WKUserContentController`,
`WKNavigationAction`, `WKScriptMessage`, `WKWebsiteDataStore` are
`MainThreadOnly` (constructors take `MainThreadMarker`; classes made with
`define_class!` that conform to the WK protocols need
`#[thread_kind = MainThreadOnly]`: `WKURLSchemeHandler`, `WKNavigationDelegate`,
`WKScriptMessageHandler` have `MainThreadOnly` as a supertrait).
`WKURLSchemeTask` is NOT `MainThreadOnly` (it is a plain protocol object; WebKit
calls the handler on the main thread, but the task may be answered later).
`NSHTTPURLResponse` / `NSData` / `NSURLRequest` are `AnyThread` (use
`use objc2::AnyThread;` for `::alloc()`).
Most WK methods are `unsafe fn` in objc2-web-kit (not in Foundation).

## 1. WKWebViewConfiguration

```rust
pub unsafe fn new(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration>;
pub unsafe fn setWebsiteDataStore(&self, website_data_store: &WKWebsiteDataStore);
pub unsafe fn userContentController(&self) -> Retained<WKUserContentController>;
pub unsafe fn setUserContentController(&self, c: &WKUserContentController);
pub unsafe fn setURLSchemeHandler_forURLScheme(
    &self,
    url_scheme_handler: Option<&ProtocolObject<dyn WKURLSchemeHandler>>,
    url_scheme: &NSString,
);
pub unsafe fn urlSchemeHandlerForURLScheme(&self, url_scheme: &NSString)
    -> Option<Retained<ProtocolObject<dyn WKURLSchemeHandler>>>;
```
WebKit retains the scheme handler; `setURLSchemeHandler` must be called before
the `WKWebView` is created from the configuration, and a scheme can be
registered once per configuration (a second call raises an NSException).
Custom schemes must not be `http` / `https` / `file` etc.

## 2. WKWebsiteDataStore

```rust
pub unsafe fn nonPersistentDataStore(mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore>;
pub unsafe fn defaultDataStore(mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore>; // do NOT use (writes ~/Library)
```

## 3. WKUserContentController

```rust
pub unsafe fn addScriptMessageHandler_name(
    &self,
    script_message_handler: &ProtocolObject<dyn WKScriptMessageHandler>,
    name: &NSString,
);
pub unsafe fn removeScriptMessageHandlerForName(&self, name: &NSString);
pub unsafe fn removeAllScriptMessageHandlers(&self);
```
The controller RETAINS the handler: it is a retain cycle if the handler owns the
web view or the controller, hence `removeAllScriptMessageHandlers` on teardown
(`applicationWillTerminate:`, see global constraints). JS side:
`window.webkit.messageHandlers.<name>.postMessage(obj)`.

## 4. WKScriptMessageHandler / WKScriptMessage

```rust
// protocol: NSObjectProtocol + MainThreadOnly
unsafe fn userContentController_didReceiveScriptMessage(
    &self,
    user_content_controller: &WKUserContentController,
    message: &WKScriptMessage,
);   // selector: userContentController:didReceiveScriptMessage:

// WKScriptMessage
pub unsafe fn body(&self) -> Retained<AnyObject>;      // NSString / NSNumber / NSDictionary / NSArray / NSNull
pub unsafe fn name(&self) -> Retained<NSString>;
pub unsafe fn webView(&self) -> Option<Retained<WKWebView>>;
```
To read a string body: `body.downcast_ref::<NSString>()` (`AnyObject::downcast_ref`
needs the class to implement `ClassType`; NSString does). For a JSON body prefer
posting `JSON.stringify(obj)` from the page and reading an `NSString`, which avoids
walking NSDictionary types.

## 5. WKWebView

```rust
// extern_class!: #[unsafe(super(NSView, NSResponder, NSObject))] #[thread_kind = MainThreadOnly]
pub unsafe fn initWithFrame_configuration(
    this: Allocated<Self>, frame: CGRect, configuration: &WKWebViewConfiguration,
) -> Retained<Self>;
pub unsafe fn loadRequest(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>>;
pub unsafe fn loadHTMLString_baseURL(&self, ...) -> Option<Retained<WKNavigation>>;
pub unsafe fn reload(&self) -> Option<Retained<WKNavigation>>;
pub unsafe fn reloadFromOrigin(&self) -> Option<Retained<WKNavigation>>;
pub unsafe fn stopLoading(&self);
pub unsafe fn URL(&self) -> Option<Retained<NSURL>>;
pub unsafe fn isLoading(&self) -> bool;
pub unsafe fn configuration(&self) -> Retained<WKWebViewConfiguration>;
pub unsafe fn setNavigationDelegate(
    &self, navigation_delegate: Option<&ProtocolObject<dyn WKNavigationDelegate>>);
pub unsafe fn setUnderPageBackgroundColor(&self, c: Option<&NSColor>);   // macOS 12+
pub unsafe fn setInspectable(&self, inspectable: bool);                  // macOS 13.3+
pub unsafe fn setAllowsMagnification(&self, b: bool);
pub unsafe fn setPageZoom(&self, page_zoom: CGFloat);
pub unsafe fn evaluateJavaScript_completionHandler(
    &self,
    java_script_string: &NSString,
    completion_handler: Option<&block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
);
```
`WKWebView` has no `alloc` of its own: use `WKWebView::alloc(mtm)` (MainThreadOnly
`ClassType`), then `initWithFrame_configuration(alloc, CGRect, &cfg)`; the frame
type is `objc2_core_foundation::CGRect` (= `objc2_foundation::NSRect`).
`setNavigationDelegate` is a WEAK reference in WebKit: keep the delegate
`Retained` alive yourself. (The configuration retains the scheme handler and the
content controller retains script handlers; keep your own `Retained` anyway.)
The `WKWebView` header files are `#[cfg(target_os = "macos")]` + feature
`objc2-app-kit`; both are on.

Completion block: both pointers may be null; exactly one of them is non-null.
Create with `block2::RcBlock::new(|result: *mut AnyObject, error: *mut NSError| { .. })`
and pass `Some(&block)` (an `RcBlock<F>` derefs to `DynBlock<F>`; the block is
copied by WebKit, so dropping your `RcBlock` right after the call is fine). The
closure must be `'static` (own what it captures: `Rc` / `Arc` / ids, not borrows).

### Transparent background (the "drawsBackground" KVC)
```rust
use objc2_foundation::NSObjectNSKeyValueCoding;   // trait that provides setValue_forKey on NSObject
let no = NSNumber::new_bool(false);
view.setValue_forKey(Some(&no), &NSString::from_str("drawsBackground"));   // unsafe fn
```
`WKWebView` derefs to `NSObject`, so the trait method resolves directly. The
signature is `unsafe fn setValue_forKey(&self, value: Option<&AnyObject>, key: &NSString)`
(`&NSNumber` coerces to `&AnyObject` via `Deref`).

### Subclassing WKWebView
```rust
define_class!(
    #[unsafe(super(WKWebView))]            // one entry is enough; objc2 builds the chain
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaViewerWebView"]
    pub struct ViewerWebView;
    unsafe impl NSObjectProtocol for ViewerWebView {}
    impl ViewerWebView {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool { false }
    }
);
```
Create with `msg_send![ViewerWebView::alloc(mtm), initWithFrame: NSRect, configuration: &*cfg]`
(a `Retained<ViewerWebView>`; `ivars` would need `set_ivars` before the init, as
in `platform/macos/menu.rs`). Calling `[super performKeyEquivalent:]` from the
override is `msg_send![super(self), performKeyEquivalent: event]`.

## 6. WKURLSchemeHandler / WKURLSchemeTask

```rust
// protocol WKURLSchemeHandler: NSObjectProtocol + MainThreadOnly
unsafe fn webView_startURLSchemeTask(
    &self, web_view: &WKWebView, url_scheme_task: &ProtocolObject<dyn WKURLSchemeTask>);
        // selector: webView:startURLSchemeTask:
unsafe fn webView_stopURLSchemeTask(
    &self, web_view: &WKWebView, url_scheme_task: &ProtocolObject<dyn WKURLSchemeTask>);
        // selector: webView:stopURLSchemeTask:

// protocol WKURLSchemeTask: NSObjectProtocol   (NOT MainThreadOnly)
unsafe fn request(&self) -> Retained<NSURLRequest>;
unsafe fn didReceiveResponse(&self, response: &NSURLResponse);
unsafe fn didReceiveData(&self, data: &NSData);
unsafe fn didFinish(&self);
unsafe fn didFailWithError(&self, error: &NSError);
```
Rules (WebKit raises an NSException when broken): call `didReceiveResponse` once
before any `didReceiveData`; after `didFinish` / `didFailWithError` the task must
not be touched; after `stopURLSchemeTask` is delivered for a task, calling any
of these methods on it raises. If a task is answered asynchronously, keep it as
`Retained<ProtocolObject<dyn WKURLSchemeTask>>` and drop it on `stop`.
`task.request().URL()` gives `Option<Retained<NSURL>>`; `NSURL::path()` /
`absoluteString()` for routing. Class conformance inside `define_class!`:
```rust
unsafe impl WKURLSchemeHandler for ViewerSchemeHandler {
    #[unsafe(method(webView:startURLSchemeTask:))]
    fn start(&self, web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) { .. }
    #[unsafe(method(webView:stopURLSchemeTask:))]
    fn stop(&self, web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) { .. }
}
```
Pass it to the configuration with `ProtocolObject::from_ref(&*handler)`.

### NSHTTPURLResponse (objc2-foundation, safe fn)
```rust
use objc2::AnyThread;
pub fn initWithURL_statusCode_HTTPVersion_headerFields(
    this: Allocated<Self>,
    url: &NSURL,
    status_code: NSInteger,                               // isize
    http_version: Option<&NSString>,
    header_fields: Option<&NSDictionary<NSString, NSString>>,
) -> Option<Retained<Self>>;
// NSHTTPURLResponse::alloc() needs `use objc2::AnyThread`.
// header_fields: an NSDictionary<NSString, NSString> (the probe passes None; build a
// dictionary with the NSDictionary constructors of objc2-foundation when needed).
```
Pass `&*response` to `didReceiveResponse` (`NSHTTPURLResponse` derefs to `NSURLResponse`).
Headers a document needs: `Content-Type` (with charset for text), `Content-Length`,
`Cache-Control: no-store` for the shell and documents.

### Failure path (expectation, to confirm in Task 4)
Two ways to refuse an image: (A) `didFailWithError` with
`NSError::errorWithDomain_code_userInfo(NSURLErrorDomain, NSURLErrorFileDoesNotExist, None)`
(`NSURLErrorDomain: &'static NSErrorDomain` is a static, so it needs `unsafe` to
read; `NSURLErrorFileDoesNotExist = -1100`, `NSURLErrorCancelled = -999`); (B) an
`NSHTTPURLResponse` with status 404 followed by empty data and `didFinish`.
Expectation: BOTH make `<img>.naturalWidth == 0` and fire `onerror` (A is a
failed resource load; B delivers a body that is not a decodable image). I expect
(A) is the more reliable one, because WebKit treats a failed task as a network
error regardless of status handling, so use (A) for "outside the allowed folder /
file missing" unless Task 4's real-WebView test shows otherwise. Task 4 MUST
confirm with a real `WKWebView` (spec §7.2 case: an image outside the document
folder) that `naturalWidth == 0` and that no response body reaches the page; if
(A) does not behave, switch to (B).

**Confirmed in Task 4 (2026-10-07, real `WKWebView`, macOS 26.3.1):** both (A) and
(B) give the `<img>` `complete == true`, `naturalWidth == 0` and exactly one
`error` event, with no script exception and no resource-timing entry; nothing
showed up in the unified log for either. noriba uses (A) (`scheme.rs::refuse`),
which needs no URL. Also observed: `../secret.png` from a document at
`noriba-viewer://app/doc/a.md` is normalised by WebKit to
`noriba-viewer://app/secret.png`, so it arrives as a shell path and is refused
there (never as a `doc/..` escape). Answering a task after
`webView:stopURLSchemeTask:` is avoided by keeping waiting tasks in a
main-thread table that the stop empties (`view024_reloading_while_an_image_is_loading_does_not_crash`
proves results arrive for stopped tasks and are dropped).

## 7. WKNavigationDelegate

```rust
// protocol WKNavigationDelegate: NSObjectProtocol + MainThreadOnly; every method is #[optional]
unsafe fn webView_decidePolicyForNavigationAction_decisionHandler(
    &self,
    web_view: &WKWebView,
    navigation_action: &WKNavigationAction,
    decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
);   // selector: webView:decidePolicyForNavigationAction:decisionHandler:
unsafe fn webViewWebContentProcessDidTerminate(&self, web_view: &WKWebView);
        // selector: webViewWebContentProcessDidTerminate:
unsafe fn webView_didFinishNavigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>);
unsafe fn webView_didFailNavigation_withError(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError);
unsafe fn webView_didFailProvisionalNavigation_withError(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError);

pub struct WKNavigationActionPolicy(pub NSInteger);  // Cancel = 0, Allow = 1, Download = 2
pub struct WKNavigationType(pub NSInteger);          // LinkActivated 0, FormSubmitted 1, BackForward 2, Reload 3, FormResubmitted 4, Other -1
// WKNavigationAction
pub unsafe fn request(&self) -> Retained<NSURLRequest>;
pub unsafe fn navigationType(&self) -> WKNavigationType;
pub unsafe fn targetFrame(&self) -> Option<Retained<WKFrameInfo>>;   // None = new window (target=_blank)
pub unsafe fn modifierFlags(&self) -> NSEventModifierFlags;
```
The decision handler is a `&DynBlock`: call it exactly once, synchronously
inside the delegate method, with `decision_handler.call((WKNavigationActionPolicy::Cancel,))`
(the argument is a tuple; verified to compile). Answer synchronously: do not keep
the reference. A `Cancel` plus an own action (open the URL in the browser, post
`PendingInput`) is the intended use; `Allow` for `Other` (the initial load) and
the `noriba-viewer://` shell.

## 8. NSEvent local monitor (objc2-app-kit)

```rust
pub unsafe fn addLocalMonitorForEventsMatchingMask_handler(
    mask: NSEventMask,
    block: &block2::DynBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent>,
) -> Option<Retained<AnyObject>>;
pub unsafe fn removeMonitor(event_monitor: &AnyObject);
```
The closure returns the event pointer to pass the event on (`e.as_ptr()`), or
`std::ptr::null_mut()` to swallow it. Create with
`RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent { .. })`. The monitor object
is retained by AppKit until `removeMonitor`; keep the returned `Retained<AnyObject>`
and remove it on teardown. The closure runs on the main thread inside event
dispatch: never touch `RefCell<App>` there except through
`TerminalView::dispatch(PendingInput::..)`.

## 9. NSView / CALayer bits (objc2-app-kit / objc2-quartz-core; safe fns)

```rust
NSView::setWantsLayer(&self, bool);               NSView::layer(&self) -> Option<Retained<CALayer>>;
NSView::setHidden(&self, bool);                   NSView::setFrame(&self, NSRect);
NSView::addSubview(&self, &NSView);               NSView::addSubview_positioned_relativeTo(&self, &NSView, NSWindowOrderingMode, Option<&NSView>);
NSView::removeFromSuperview(&self);
CALayer::setCornerRadius(&self, CGFloat);         CALayer::setMaskedCorners(&self, CACornerMask);
CALayer::setMasksToBounds(&self, bool);           CALayer::setOpaque(&self, bool);   CALayer::isOpaque(&self) -> bool;
CACornerMask::{LayerMinXMinYCorner, LayerMaxXMinYCorner, LayerMinXMaxYCorner, LayerMaxXMaxYCorner}  // bitflags
```
`CACornerMask` has `MinY` = the bottom edge in an unflipped layer and the TOP edge
in a flipped one: check on screen. (Correction from Task 3: a `WKWebView`'s
layer IS flipped on this Mac, `layer.contentsAreFlipped()` is true, so its
bottom corners are the `MaxY` ones; `TerminalView` is flipped too.) `setWantsLayer(true)` must precede reading `layer()`.

## 10. define_class! conformance (objc2 0.6.4)

- `#[thread_kind = MainThreadOnly]` is required for any class conforming to a
  `MainThreadOnly` protocol (the three WK delegate / handler protocols).
- `unsafe impl NSObjectProtocol for X {}` first, then `unsafe impl <WKProtocol> for X { #[unsafe(method(sel:))] fn .. }`
  with SAFE `fn`s whose Rust signature matches the generated trait's one (with
  `&self`). A method not listed in an `#[optional]` protocol is simply not
  implemented (WebKit uses `respondsToSelector:`).
- One class may conform to several protocols (the probe has one `ProbeHandler`
  conforming to script handler + scheme handler + navigation delegate); use
  separate classes if the lifetimes differ.
- No early `return` of a `bool` in a method body (existing note in
  `platform/macos/menu.rs`); write a single expression.
- Class names (`#[name = ".."]`) must be unique per process: use `Noriba...`.

## 11. Metal overlay (Task 1 code)

`MetalBackend::set_clear_color([r, g, b, a])` (default `[0, 0, 0, 1]`; affects
full frames and `render_offscreen`; partial frames keep loading) and
`MetalBackend::set_layer_opaque(bool)`. A transparent overlay needs both `set_clear_color([0.0; 4])` and
`set_layer_opaque(false)`. Blending (read from `create_pipeline`): the solid /
rounded-rect pipelines blend RGB with `SourceAlpha / OneMinusSourceAlpha` and
alpha with `One / OneMinusSourceAlpha`, so over a transparent clear the result
is premultiplied (RGB = c * a, A = a), which is what a `CAMetalLayer` composites
by default; the textured (glyph) pipeline uses `One / OneMinusSourceAlpha`
(premultiplied source). Not yet checked on screen: Task 7's first overlay frame
should confirm there is no dark fringe on translucent edges.

## 12. Verified probe source

Compiled with `cargo check -p noriba-gui --example wk_probe` and run once
(creating the classes, a configuration, a web view, a JS call and a monitor) on
2026-10-07; the example was deleted afterwards (it is not in the repo).

```rust
#![cfg(target_os = "macos")]
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSNumber, NSObject, NSObjectNSKeyValueCoding,
    NSObjectProtocol, NSString, NSURL, NSURLRequest, NSDictionary,
};
use objc2_quartz_core::CACornerMask;
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKScriptMessage, WKScriptMessageHandler, WKURLSchemeHandler, WKURLSchemeTask,
    WKUserContentController, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaProbeHandler"]
    pub struct ProbeHandler;

    unsafe impl NSObjectProtocol for ProbeHandler {}

    unsafe impl WKScriptMessageHandler for ProbeHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _c: &WKUserContentController, message: &WKScriptMessage) {
            let _body: Retained<AnyObject> = unsafe { message.body() };
        }
    }

    unsafe impl WKURLSchemeHandler for ProbeHandler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _w: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            let req = unsafe { task.request() };
            let url = req.URL().unwrap();
            let status: isize = 200;
            let resp = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
                NSHTTPURLResponse::alloc(),
                &url,
                status,
                Some(&NSString::from_str("HTTP/1.1")),
                None::<&NSDictionary<NSString, NSString>>,
            )
            .unwrap();
            unsafe {
                task.didReceiveResponse(&resp);
                task.didReceiveData(&NSData::with_bytes(b"x"));
                task.didFinish();
            }
        }
        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _w: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }

    unsafe impl WKNavigationDelegate for ProbeHandler {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _w: &WKWebView,
            action: &WKNavigationAction,
            handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let _r: Retained<NSURLRequest> = unsafe { action.request() };
            handler.call((WKNavigationActionPolicy::Cancel,));
        }
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, _w: &WKWebView) {}
        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _w: &WKWebView, _n: Option<&WKNavigation>) {}
    }
);

define_class!(
    // SAFETY: WKWebView allows subclassing; no Drop.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaProbeWebView"]
    pub struct ProbeWebView;

    unsafe impl NSObjectProtocol for ProbeWebView {}

    impl ProbeWebView {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, _event: &NSEvent) -> bool {
            false
        }
    }
);

fn main() {
    let mtm = MainThreadMarker::new().unwrap();
    unsafe {
        let cfg = WKWebViewConfiguration::new(mtm);
        cfg.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        let handler: Retained<ProbeHandler> = msg_send![ProbeHandler::alloc(mtm), init];
        cfg.setURLSchemeHandler_forURLScheme(
            Some(ProtocolObject::from_ref(&*handler)),
            &NSString::from_str("noriba-viewer"),
        );
        let ucc = cfg.userContentController();
        ucc.addScriptMessageHandler_name(
            ProtocolObject::from_ref(&*handler),
            &NSString::from_str("noriba"),
        );
        ucc.removeAllScriptMessageHandlers();
        let view: Retained<ProbeWebView> = msg_send![
            ProbeWebView::alloc(mtm),
            initWithFrame: objc2_foundation::NSRect::ZERO,
            configuration: &*cfg
        ];
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*handler)));
        view.setUnderPageBackgroundColor(None);
        let no = NSNumber::new_bool(false);
        view.setValue_forKey(Some(&no), &NSString::from_str("drawsBackground"));
        let block = RcBlock::new(|_r: *mut AnyObject, _e: *mut NSError| {});
        view.evaluateJavaScript_completionHandler(&NSString::from_str("1"), Some(&block));
        let _ = view.reload();
        let _ = NSURL::URLWithString(&NSString::from_str("x"));
        let mon_block = RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent { e.as_ptr() });
        let mon = NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown,
            &mon_block,
        )
        .unwrap();
        NSEvent::removeMonitor(&mon);
        let _ = NSEventModifierFlags::Command;
        let layer = view.layer().unwrap();
        layer.setCornerRadius(8.0);
        layer.setMaskedCorners(CACornerMask::LayerMinXMinYCorner);
    }
}
```
