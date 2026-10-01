//! A stand-in for AppKit's `NSDraggingInfo`: only the two methods noriba's
//! drag callbacks call (`draggingLocation`, `draggingPasteboard`) are
//! implemented; the protocol's other required methods are never sent to
//! this object by noriba, so they keep objc2's default forwarding (which
//! would raise "unrecognized selector" if AppKit ever asked). The
//! pasteboard is a uniquely named one, never the general pasteboard.

use std::cell::RefCell;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSDraggingInfo, NSPasteboard, NSPasteboardWriting};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSPoint, NSURL};

#[doc(hidden)]
pub struct FakeDraggingInfoIvars {
    location: NSPoint,
    pasteboard: RefCell<Option<Retained<NSPasteboard>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoribaFakeDraggingInfo"]
    #[ivars = FakeDraggingInfoIvars]
    pub struct FakeDraggingInfo;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for FakeDraggingInfo {}

    // Not declared as conforming to `NSDraggingInfo`: objc2 would then
    // demand all ~20 required protocol methods at class registration. The
    // drag callbacks only message `draggingLocation` / `draggingPasteboard`,
    // and Objective-C dispatch does not check protocol conformance.
    impl FakeDraggingInfo {
        #[unsafe(method(draggingLocation))]
        fn dragging_location(&self) -> NSPoint {
            self.ivars().location
        }

        #[unsafe(method_id(draggingPasteboard))]
        fn dragging_pasteboard(&self) -> Retained<NSPasteboard> {
            self.ivars()
                .pasteboard
                .borrow()
                .clone()
                .expect("FakeDraggingInfo used after release()")
        }
    }
);

impl FakeDraggingInfo {
    /// A drag at `location` (window coordinates) carrying `paths` as file URLs.
    pub fn new(mtm: MainThreadMarker, location: NSPoint, paths: &[PathBuf]) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(FakeDraggingInfoIvars {
            location,
            pasteboard: RefCell::new(None),
        });
        // SAFETY: NSObject's designated initializer on a fresh allocation.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        pasteboard.clearContents();
        let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
            .iter()
            .map(|p| ProtocolObject::from_retained(NSURL::from_file_path(p).expect("file URL")))
            .collect();
        assert!(
            pasteboard.writeObjects(&NSArray::from_retained_slice(&urls)),
            "writing the file URLs to the drag pasteboard failed"
        );
        *this.ivars().pasteboard.borrow_mut() = Some(pasteboard);
        this
    }

    /// The object as the `id` the drag callbacks take (they declare their
    /// argument as `id<NSDraggingInfo>`; conformance is not checked at
    /// dispatch).
    pub fn as_info(&self) -> &ProtocolObject<dyn NSDraggingInfo> {
        // SAFETY: `ProtocolObject` is a transparent wrapper over an
        // Objective-C object; the callbacks only send the two selectors
        // this class implements.
        unsafe { &*(self as *const Self as *const ProtocolObject<dyn NSDraggingInfo>) }
    }

    /// Release the uniquely named pasteboard (call when done).
    pub fn release(&self) {
        if let Some(pb) = self.ivars().pasteboard.borrow_mut().take() {
            // Not bound in objc2-app-kit 0.3.2.
            // SAFETY: `-[NSPasteboard releaseGlobally]` takes no arguments
            // and returns void.
            let _: () = unsafe { msg_send![&*pb, releaseGlobally] };
        }
    }
}
