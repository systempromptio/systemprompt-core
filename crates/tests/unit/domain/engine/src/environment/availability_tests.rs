use systemprompt_engine::environment::availability::{
    AdministratorModePolicy, AvailabilityInputs, HostPlatform, RuntimeSurface, mode_availability,
    offers, require,
};
use systemprompt_engine::environment::{
    ExecutionMode, InstanceModePolicy, ModeAvailability, ModeUnavailable,
};

const SURFACES: [RuntimeSurface; 3] = [
    RuntimeSurface::Desktop,
    RuntimeSurface::Headless,
    RuntimeSurface::ServerRole,
];
const PLATFORMS: [HostPlatform; 4] = [
    HostPlatform::MacOs,
    HostPlatform::Linux,
    HostPlatform::Windows,
    HostPlatform::Other,
];
const NO_BACKEND: ModeAvailability = ModeAvailability::Unavailable {
    reason: ModeUnavailable::NoSandboxBackend,
};

fn inputs<'a>(
    surface: RuntimeSurface,
    platform: HostPlatform,
    backend: ModeAvailability,
    instance: &'a InstanceModePolicy,
    administrator: &'a AdministratorModePolicy,
) -> AvailabilityInputs<'a> {
    AvailabilityInputs {
        surface,
        platform,
        backend,
        remote_enabled: true,
        instance,
        administrator,
    }
}

fn expected(
    surface: RuntimeSurface,
    platform: HostPlatform,
    backend: bool,
    mode: ExecutionMode,
) -> Result<(), ModeUnavailable> {
    let has_backend = backend && matches!(platform, HostPlatform::MacOs | HostPlatform::Linux);
    match (surface, mode) {
        (RuntimeSurface::ServerRole, ExecutionMode::Unrestricted | ExecutionMode::Sandboxed) => {
            Err(ModeUnavailable::NotOnThisSurface)
        },
        (_, ExecutionMode::Unrestricted) => Ok(()),
        (RuntimeSurface::ServerRole, ExecutionMode::Remote) | (_, ExecutionMode::Sandboxed) => {
            if has_backend {
                Ok(())
            } else {
                Err(ModeUnavailable::NoSandboxBackend)
            }
        },
        (_, ExecutionMode::Remote) => Ok(()),
    }
}

#[test]
fn every_cell_matches_the_table() {
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    for surface in SURFACES {
        for platform in PLATFORMS {
            for backend in [true, false] {
                let probe = if backend {
                    ModeAvailability::Available
                } else {
                    NO_BACKEND
                };
                let inputs = inputs(surface, platform, probe, &instance, &administrator);
                for mode in ExecutionMode::ALL {
                    let want = expected(surface, platform, backend, mode);
                    assert_eq!(
                        require(&inputs, mode),
                        want.map(|()| mode),
                        "{surface:?} {platform:?} backend={backend} {mode}"
                    );
                }
            }
        }
    }
}

#[test]
fn native_windows_refuses_sandboxed_even_if_a_probe_says_otherwise() {
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    let windows = inputs(
        RuntimeSurface::Desktop,
        HostPlatform::Windows,
        ModeAvailability::Available,
        &instance,
        &administrator,
    );
    assert_eq!(
        require(&windows, ExecutionMode::Sandboxed),
        Err(ModeUnavailable::NoSandboxBackend)
    );
    assert!(mode_availability(&windows, ExecutionMode::Unrestricted).is_available());
    assert!(mode_availability(&windows, ExecutionMode::Remote).is_available());
}

#[test]
fn a_linux_desktop_without_a_backend_is_refused_not_downgraded() {
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    let linux = inputs(
        RuntimeSurface::Desktop,
        HostPlatform::Linux,
        NO_BACKEND,
        &instance,
        &administrator,
    );
    assert_eq!(
        require(&linux, ExecutionMode::Sandboxed),
        Err(ModeUnavailable::NoSandboxBackend)
    );
}

#[test]
fn policies_only_narrow() {
    let instance = InstanceModePolicy::try_new([ExecutionMode::Remote]).expect("one mode");
    let administrator = AdministratorModePolicy {
        forbidden: [ExecutionMode::Unrestricted].into_iter().collect(),
    };
    let narrowed = inputs(
        RuntimeSurface::Desktop,
        HostPlatform::Linux,
        ModeAvailability::Available,
        &instance,
        &administrator,
    );
    let got: Vec<_> = offers(&narrowed)
        .into_iter()
        .map(|o| (o.mode, o.availability))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                ExecutionMode::Unrestricted,
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::DisabledByAdministrator
                }
            ),
            (
                ExecutionMode::Sandboxed,
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::DisabledByInstance
                }
            ),
            (ExecutionMode::Remote, ModeAvailability::Available),
        ]
    );
    let all = InstanceModePolicy::every_mode();
    let none = AdministratorModePolicy::default();
    let no_backend = inputs(
        RuntimeSurface::Desktop,
        HostPlatform::Linux,
        NO_BACKEND,
        &all,
        &none,
    );
    assert_eq!(
        require(&no_backend, ExecutionMode::Sandboxed),
        Err(ModeUnavailable::NoSandboxBackend)
    );
}

#[test]
fn remote_needs_the_instance_to_enable_it() {
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    let mut off = inputs(
        RuntimeSurface::Desktop,
        HostPlatform::MacOs,
        ModeAvailability::Available,
        &instance,
        &administrator,
    );
    off.remote_enabled = false;
    assert_eq!(
        require(&off, ExecutionMode::Remote),
        Err(ModeUnavailable::NotEnabledOnThisInstance)
    );
}

#[test]
fn this_machine_reports_its_own_platform() {
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    let here =
        AvailabilityInputs::this_machine(RuntimeSurface::Desktop, true, &instance, &administrator);
    assert_eq!(here.platform, HostPlatform::current());
    assert!(mode_availability(&here, ExecutionMode::Unrestricted).is_available());
}
