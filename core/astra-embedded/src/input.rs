//! Embedded input abstractions covering touchscreens, rotary encoders, and hardware buttons.

/// Integer screen coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Identifier for a physical panel button or keypad switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareButtonId(pub u16);

/// Unified `no_std` input event emitted by embedded drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedInputEvent {
    PointerMoved(Point),
    PointerPressed(Point),
    PointerReleased(Point),
    /// Multi-touch contact began for hardware slot `id`.
    TouchPressed { id: u8, point: Point },
    /// Multi-touch contact moved for hardware slot `id`.
    TouchMoved { id: u8, point: Point },
    /// Multi-touch contact ended for hardware slot `id`.
    TouchReleased { id: u8, point: Point },
    /// Multi-touch contact cancelled for hardware slot `id`.
    TouchCancelled { id: u8 },
    KeyPressed(u32),
    KeyReleased(u32),
    EncoderRotated(i32),
    EncoderPressed,
    HardwareButton { id: HardwareButtonId, pressed: bool },
}

/// Trait implemented by touch controllers, rotary encoders, and GPIO button scanners.
pub trait InputDeviceDriver {
    fn poll_event(&mut self) -> Option<EmbeddedInputEvent>;
}
