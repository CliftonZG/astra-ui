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
