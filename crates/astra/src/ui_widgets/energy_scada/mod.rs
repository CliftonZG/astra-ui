//! Home Energy, SCADA & Industrial Mimic Metaphors:
//! - Smart energy / solar power-flow diagram (`energy_flow_view`)
//! - P&ID pipe, rotating valve & pressurized tank mimic (`pid_mimic_view`)
//! - Bench digital multimeter (`multimeter_view`)
//! - Interactive 8-bit binary register with Hex/Dec/ASCII decode (`binary_register_view`)

mod bench_meter;
mod energy_pid;

pub use bench_meter::{
    binary_register_view, multimeter_view, paint_binary_register, paint_multimeter,
    BinaryRegisterSpec, MultimeterSpec,
};
pub use energy_pid::{
    energy_flow_view, paint_energy_flow, paint_pid_mimic, pid_mimic_view, EnergyFlowSpec,
    PidMimicSpec,
};
