use std::ffi::{c_void, CString};
use std::fs;
use std::mem::MaybeUninit;
use std::path::Path;

use zero_iree_sys as sys;
use zero_npu_contract::{ClassId, DeviceIdentity, PHOENIX_ACCEL_NODE};
use zero_runtime_contract::{IreeNpuRuntime, ModelContract, RuntimeConfig, RuntimeError};

const AMD_VENDOR_ID: u16 = 0x1022;
const PHOENIX_DEVICE_ID: u16 = 0x1502;
const PHOENIX_BDF: &str = "0000:14:00.1";
const AMD_XDNA_DRIVER: &str = "amdxdna";
const PHOENIX_ROWS: u8 = 4;
const PHOENIX_COLUMNS: u8 = 4;

// IREE element-type bitfields from the pinned buffer_view.h definitions:
// FLOAT_32 = (FLOAT_IEEE 0x21 << 24) | 32; INT_32 = (INTEGER 0x10 << 24) | 32.
const IREE_ELEMENT_FLOAT_32: u32 = 0x2100_0020;
const IREE_ELEMENT_INT_32: u32 = 0x1000_0020;
const IREE_ENCODING_DENSE_ROW_MAJOR: u32 = 1;

pub struct PhoenixIreeRuntime {
    registry: *mut sys::iree_hal_driver_registry_t,
    instance: *mut sys::iree_runtime_instance_t,
    driver: *mut sys::iree_hal_driver_t,
    device: *mut sys::iree_hal_device_t,
    session: *mut sys::iree_runtime_session_t,
    call: MaybeUninit<sys::iree_runtime_call_t>,
    call_initialized: bool,
    input_buffer: *mut sys::iree_hal_buffer_t,
    input_view: *mut sys::iree_hal_buffer_view_t,
    input_byte_length: sys::iree_device_size_t,
    input_feature_count: usize,
    output_element_count: usize,
    class_count: u16,
}

impl PhoenixIreeRuntime {
    pub fn new() -> Self {
        Self {
            registry: std::ptr::null_mut(),
            instance: std::ptr::null_mut(),
            driver: std::ptr::null_mut(),
            device: std::ptr::null_mut(),
            session: std::ptr::null_mut(),
            call: MaybeUninit::zeroed(),
            call_initialized: false,
            input_buffer: std::ptr::null_mut(),
            input_view: std::ptr::null_mut(),
            input_byte_length: 0,
            input_feature_count: 0,
            output_element_count: 0,
            class_count: 0,
        }
    }

    fn initialize_runtime(&mut self, config: &RuntimeConfig) -> Result<(), RuntimeError> {
        config.validate().map_err(|error| RuntimeError {
            stage: "CONFIG",
            detail: error.to_string(),
        })?;

        if !self.registry.is_null()
            || !self.instance.is_null()
            || !self.driver.is_null()
            || !self.device.is_null()
            || !self.session.is_null()
        {
            return Err(runtime_error(
                "RUNTIME_STATE",
                "Phoenix runtime initialization may only be performed once",
            ));
        }

        let allocator = system_allocator();
        check_status("DRIVER_REGISTRY_ALLOCATE", unsafe {
            sys::iree_hal_driver_registry_allocate(allocator, &mut self.registry)
        })?;
        if self.registry.is_null() {
            return Err(runtime_error(
                "DRIVER_REGISTRY_ALLOCATE",
                "IREE returned success without a driver registry",
            ));
        }
        // amdxdna is an external HAL driver. IREE's
        // use_all_available_drivers() only registers core drivers, so register
        // the external factory explicitly into a private registry. This keeps
        // ZERO's runtime restricted to Phoenix amdxdna (no CPU/GPU providers).
        check_status("AMDXDNA_DRIVER_REGISTER", unsafe {
            sys::iree_hal_amdxdna_driver_module_register(self.registry)
        })?;

        let mut options = MaybeUninit::<sys::iree_runtime_instance_options_t>::uninit();
        unsafe {
            sys::iree_runtime_instance_options_initialize(options.as_mut_ptr());
        }
        let mut options = unsafe { options.assume_init() };
        options.driver_registry = self.registry;
        check_status("INSTANCE_CREATE", unsafe {
            sys::iree_runtime_instance_create(&options, allocator, &mut self.instance)
        })?;
        if self.instance.is_null() {
            return Err(runtime_error(
                "INSTANCE_CREATE",
                "IREE returned success without an instance handle",
            ));
        }

        let registry = unsafe { sys::iree_runtime_instance_driver_registry(self.instance) };
        if registry.is_null() {
            return Err(runtime_error(
                "DRIVER_REGISTRY",
                "IREE runtime instance did not expose a HAL driver registry",
            ));
        }

        let driver_name = string_view(AMD_XDNA_DRIVER);
        check_status("DRIVER_CREATE", unsafe {
            sys::iree_hal_driver_registry_try_create(
                registry,
                driver_name,
                allocator,
                &mut self.driver,
            )
        })?;
        if self.driver.is_null() {
            return Err(runtime_error(
                "DRIVER_CREATE",
                "IREE returned success without an amdxdna driver handle",
            ));
        }

        // The path is passed through the explicit driver path argument. The
        // rows/columns/command-chain options are passed as typed key/value pairs.
        let params = [
            string_pair("amdxdna_n_core_rows", "4"),
            string_pair("amdxdna_n_core_cols", "4"),
            string_pair("amdxdna_cmd_chain", "0"),
        ];
        // AMD-XDNA requires a live async proactor pool in the device-create
        // parameters. The device retains its own pool reference, so ZERO
        // releases its temporary reference immediately after device creation.
        let mut proactor_pool = std::ptr::null_mut();
        let proactor_status = unsafe {
            sys::iree_async_proactor_pool_create(
                1,
                std::ptr::null(),
                sys::iree_async_proactor_pool_options_default(),
                allocator,
                &mut proactor_pool,
            )
        };
        if let Err(error) = check_status("PROACTOR_POOL_CREATE", proactor_status) {
            if !proactor_pool.is_null() {
                unsafe { sys::iree_async_proactor_pool_release(proactor_pool) };
            }
            return Err(error);
        }
        if proactor_pool.is_null() {
            return Err(runtime_error(
                "PROACTOR_POOL_CREATE",
                "IREE returned success without an async proactor pool",
            ));
        }

        let mut create_params =
            unsafe { std::mem::zeroed::<sys::iree_hal_device_create_params_t>() };
        create_params.proactor_pool = proactor_pool;
        let device_status = unsafe {
            sys::iree_hal_driver_create_device_by_path(
                self.driver,
                driver_name,
                string_view(PHOENIX_ACCEL_NODE),
                params.len(),
                params.as_ptr(),
                &create_params,
                allocator,
                &mut self.device,
            )
        };
        unsafe { sys::iree_async_proactor_pool_release(proactor_pool) };
        check_status("DEVICE_CREATE", device_status)?;
        if self.device.is_null() {
            return Err(runtime_error(
                "DEVICE_CREATE",
                "amdxdna HAL returned success without a device handle",
            ));
        }
        Ok(())
    }

    fn load_model(&mut self, path: &str, contract: &ModelContract) -> Result<(), RuntimeError> {
        contract.validate().map_err(|error| RuntimeError {
            stage: "MODEL_CONTRACT",
            detail: error.to_string(),
        })?;
        self.load_model_inner(
            path,
            &contract.entry_point,
            contract.input_feature_count as usize,
            contract.class_count,
            1,
        )
    }

    #[cfg(feature = "dispatch-smoke")]
    fn load_dispatch_fixture(
        &mut self,
        path: &str,
        entry_point: &str,
        input_feature_count: usize,
        class_count: u16,
    ) -> Result<(), RuntimeError> {
        if entry_point.trim().is_empty()
            || !entry_point.contains('.')
            || entry_point.starts_with('.')
            || entry_point.ends_with('.')
        {
            return Err(runtime_error(
                "FIXTURE_ENTRY_POINT",
                "fixture entry point must be fully qualified as module.function",
            ));
        }
        if input_feature_count == 0 || class_count < 2 {
            return Err(runtime_error(
                "FIXTURE_CONTRACT",
                "fixture dimensions must be positive and class count must be at least two",
            ));
        }
        self.load_model_inner(
            path,
            entry_point,
            input_feature_count,
            class_count,
            input_feature_count,
        )
    }

    fn load_model_inner(
        &mut self,
        path: &str,
        entry_point: &str,
        input_feature_count: usize,
        class_count: u16,
        output_element_count: usize,
    ) -> Result<(), RuntimeError> {
        if self.device.is_null() || !self.session.is_null() || self.call_initialized {
            return Err(runtime_error(
                "MODEL_STATE",
                "runtime must have one device and no previously loaded model",
            ));
        }
        if !Path::new(path).is_file() {
            return Err(runtime_error(
                "MODEL_PATH",
                format!("VMFB file does not exist: {path}"),
            ));
        }
        let c_path = CString::new(path)
            .map_err(|_| runtime_error("MODEL_PATH", "VMFB path contains an interior NUL"))?;

        let allocator = system_allocator();
        let mut session_options = MaybeUninit::<sys::iree_runtime_session_options_t>::uninit();
        unsafe {
            sys::iree_runtime_session_options_initialize(session_options.as_mut_ptr());
        }
        let session_options = unsafe { session_options.assume_init() };

        check_status("SESSION_CREATE", unsafe {
            sys::iree_runtime_session_create_with_device(
                self.instance,
                &session_options,
                self.device,
                allocator,
                &mut self.session,
            )
        })?;
        check_status("VMFB_LOAD", unsafe {
            sys::iree_runtime_session_append_bytecode_module_from_file(
                self.session,
                c_path.as_ptr(),
            )
        })?;

        let mut call = MaybeUninit::<sys::iree_runtime_call_t>::zeroed();
        check_status("FUNCTION_LOOKUP", unsafe {
            sys::iree_runtime_call_initialize_by_name(
                self.session,
                string_view(entry_point),
                call.as_mut_ptr(),
            )
        })?;
        self.call = call;
        self.call_initialized = true;
        self.input_feature_count = input_feature_count;
        self.output_element_count = output_element_count;
        self.class_count = class_count;

        if input_feature_count == 0 || input_feature_count > u32::MAX as usize {
            return Err(runtime_error(
                "INPUT_BUFFER_SHAPE",
                "input feature count is outside the supported IREE shape range",
            ));
        }
        let input_byte_length = input_feature_count
            .checked_mul(std::mem::size_of::<f32>())
            .and_then(|length| sys::iree_device_size_t::try_from(length).ok())
            .ok_or_else(|| {
                runtime_error(
                    "INPUT_BUFFER_SIZE",
                    "input feature buffer size exceeds the IREE device size range",
                )
            })?;
        let device_allocator = unsafe { sys::iree_hal_device_allocator(self.device) };
        if device_allocator.is_null() {
            return Err(runtime_error(
                "DEVICE_ALLOCATOR",
                "amdxdna device returned a null allocator",
            ));
        }

        // Allocate the input tensor once and reuse its device buffer for every
        // inference. The pinned IREE helper allocates from this device
        // allocator and creates the typed view without an initial H2D copy.
        let shape = input_feature_count as sys::iree_hal_dim_t;
        let buffer_params = unsafe { std::mem::zeroed::<sys::iree_hal_buffer_params_t>() };
        let empty_data = sys::iree_const_byte_span_t {
            data: std::ptr::null(),
            data_length: 0,
        };
        let mut input_view = std::ptr::null_mut();
        let input_view_status = unsafe {
            sys::iree_hal_buffer_view_allocate_buffer_copy(
                self.device,
                device_allocator,
                1,
                &shape,
                IREE_ELEMENT_FLOAT_32,
                IREE_ENCODING_DENSE_ROW_MAJOR,
                buffer_params,
                empty_data,
                &mut input_view,
            )
        };
        if let Err(error) = check_status("INPUT_BUFFER_ALLOCATE", input_view_status) {
            if !input_view.is_null() {
                unsafe { sys::iree_hal_buffer_view_release(input_view) };
            }
            return Err(error);
        }
        if input_view.is_null() {
            return Err(runtime_error(
                "INPUT_BUFFER_ALLOCATE",
                "IREE returned success without an input buffer view",
            ));
        }
        let actual_input_byte_length =
            unsafe { sys::iree_hal_buffer_view_byte_length(input_view) };
        if actual_input_byte_length != input_byte_length {
            unsafe { sys::iree_hal_buffer_view_release(input_view) };
            return Err(runtime_error(
                "INPUT_BUFFER_ALLOCATE",
                format!(
                    "IREE input view has {actual_input_byte_length} bytes; expected {input_byte_length}"
                ),
            ));
        }
        let input_buffer = unsafe { sys::iree_hal_buffer_view_buffer(input_view) };
        if input_buffer.is_null() {
            unsafe { sys::iree_hal_buffer_view_release(input_view) };
            return Err(runtime_error(
                "INPUT_BUFFER_ALLOCATE",
                "IREE input buffer view has no backing buffer",
            ));
        }
        unsafe { sys::iree_hal_buffer_retain(input_buffer) };
        self.input_buffer = input_buffer;
        self.input_view = input_view;
        self.input_byte_length = input_byte_length;
        Ok(())
    }

    /// Opens only the configured Phoenix XDNA1 device for a deterministic dispatch fixture.
    /// This does not claim that the fixture is a trained or accepted command model.
    #[cfg(feature = "dispatch-smoke")]
    pub fn initialize_phoenix(&mut self) -> Result<DeviceIdentity, RuntimeError> {
        let identity = read_phoenix_identity()?;
        self.initialize_runtime(&RuntimeConfig::phoenix())?;
        Ok(identity)
    }

    /// Loads a test-only VMFB without asserting that it contains learned inference,
    /// confidence/rejection logic, or NPU-side argmax.
    #[cfg(feature = "dispatch-smoke")]
    pub fn load_phoenix_dispatch_fixture(
        &mut self,
        path: &str,
        entry_point: &str,
        input_feature_count: usize,
        class_count: u16,
    ) -> Result<(), RuntimeError> {
        self.load_dispatch_fixture(path, entry_point, input_feature_count, class_count)
    }

    /// Dispatches a test fixture and reads its bounded i32 result from the NPU output.
    #[cfg(feature = "dispatch-smoke")]
    pub fn run_phoenix_dispatch_fixture(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError> {
        self.infer(input)
    }

    fn infer(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError> {
        if !self.call_initialized || self.device.is_null() {
            return Err(runtime_error(
                "INFERENCE_STATE",
                "no VMFB call is loaded in the Phoenix runtime",
            ));
        }
        if input.len() != self.input_feature_count {
            return Err(runtime_error(
                "INPUT_SHAPE",
                format!(
                    "expected {} input features, received {}",
                    self.input_feature_count,
                    input.len()
                ),
            ));
        }
        if input.iter().any(|value| !value.is_finite()) {
            return Err(runtime_error(
                "INPUT_NON_FINITE",
                "input contains NaN or infinity",
            ));
        }

        if self.input_buffer.is_null() || self.input_view.is_null() {
            return Err(runtime_error(
                "INPUT_BUFFER",
                "persistent Phoenix input buffer is not initialized",
            ));
        }
        let input_bytes = unsafe {
            std::slice::from_raw_parts(
                input.as_ptr().cast::<u8>(),
                input.len() * std::mem::size_of::<f32>(),
            )
        };
        let input_transfer_status = unsafe {
            sys::iree_hal_device_transfer_h2d(
                self.device,
                input_bytes.as_ptr().cast::<c_void>(),
                self.input_buffer,
                0,
                self.input_byte_length,
                0, // IREE_HAL_TRANSFER_BUFFER_FLAG_DEFAULT
                sys::iree_timeout_t {
                    type_: 0,        // IREE_TIMEOUT_ABSOLUTE
                    nanos: i64::MAX, // IREE_TIME_INFINITE_FUTURE
                },
            )
        };
        check_status("INPUT_TRANSFER", input_transfer_status)?;

        let call = unsafe { self.call.assume_init_mut() };
        let push_status =
            unsafe { sys::iree_runtime_call_inputs_push_back_buffer_view(call, self.input_view) };
        if let Err(error) = check_status("INPUT_BIND", push_status) {
            unsafe { sys::iree_runtime_call_reset(call) };
            return Err(error);
        }

        if let Err(error) = check_status("NPU_DISPATCH", unsafe {
            sys::iree_runtime_call_invoke(call, 0)
        }) {
            unsafe { sys::iree_runtime_call_reset(call) };
            return Err(error);
        }

        let mut output_view = std::ptr::null_mut();
        let output_status =
            unsafe { sys::iree_runtime_call_outputs_pop_front_buffer_view(call, &mut output_view) };
        if let Err(error) = check_status("OUTPUT_READ", output_status) {
            unsafe {
                if !output_view.is_null() {
                    sys::iree_hal_buffer_view_release(output_view);
                }
                sys::iree_runtime_call_reset(call);
            }
            return Err(error);
        }
        if output_view.is_null() {
            unsafe { sys::iree_runtime_call_reset(call) };
            return Err(runtime_error(
                "OUTPUT_READ",
                "IREE returned no output buffer view",
            ));
        }

        let result = read_class_id(output_view, self.class_count, self.output_element_count);
        unsafe {
            sys::iree_hal_buffer_view_release(output_view);
            sys::iree_runtime_call_reset(call);
        }
        result
    }
}

impl Default for PhoenixIreeRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl IreeNpuRuntime for PhoenixIreeRuntime {
    fn initialize(&mut self, config: &RuntimeConfig) -> Result<DeviceIdentity, RuntimeError> {
        let identity = read_phoenix_identity()?;
        self.initialize_runtime(config)?;
        Ok(identity)
    }

    fn load_vmfb(&mut self, path: &str, contract: &ModelContract) -> Result<(), RuntimeError> {
        self.load_model(path, contract)
    }

    fn infer_class_id(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError> {
        self.infer(input)
    }
}

impl Drop for PhoenixIreeRuntime {
    fn drop(&mut self) {
        unsafe {
            if self.call_initialized {
                sys::iree_runtime_call_deinitialize(self.call.as_mut_ptr());
                self.call_initialized = false;
            }
            if !self.input_view.is_null() {
                sys::iree_hal_buffer_view_release(self.input_view);
                self.input_view = std::ptr::null_mut();
            }
            if !self.input_buffer.is_null() {
                sys::iree_hal_buffer_release(self.input_buffer);
                self.input_buffer = std::ptr::null_mut();
            }
            if !self.session.is_null() {
                sys::iree_runtime_session_release(self.session);
                self.session = std::ptr::null_mut();
            }
            if !self.device.is_null() {
                sys::iree_hal_device_release(self.device);
                self.device = std::ptr::null_mut();
            }
            if !self.driver.is_null() {
                sys::iree_hal_driver_release(self.driver);
                self.driver = std::ptr::null_mut();
            }
            if !self.instance.is_null() {
                sys::iree_runtime_instance_release(self.instance);
                self.instance = std::ptr::null_mut();
            }
            if !self.registry.is_null() {
                sys::iree_hal_driver_registry_free(self.registry);
                self.registry = std::ptr::null_mut();
            }
        }
    }
}

fn read_class_id(
    output_view: *mut sys::iree_hal_buffer_view_t,
    class_count: u16,
    expected_output_count: usize,
) -> Result<ClassId, RuntimeError> {
    let rank = unsafe { sys::iree_hal_buffer_view_shape_rank(output_view) };
    if rank != 1
        || unsafe {
            sys::iree_hal_buffer_view_shape_dim(output_view, 0) as usize != expected_output_count
        }
    {
        return Err(runtime_error(
            "OUTPUT_SHAPE",
            format!("expected [{expected_output_count}] class IDs, received rank {rank}"),
        ));
    }
    let element_type = unsafe { sys::iree_hal_buffer_view_element_type(output_view) };
    if element_type != IREE_ELEMENT_INT_32 {
        return Err(runtime_error(
            "OUTPUT_TYPE",
            format!("expected i32 class ID output, received element type {element_type:#x}"),
        ));
    }
    let expected_bytes = expected_output_count * std::mem::size_of::<i32>();
    let byte_length = unsafe { sys::iree_hal_buffer_view_byte_length(output_view) };
    if byte_length != expected_bytes {
        return Err(runtime_error(
            "OUTPUT_LENGTH",
            format!("expected {expected_bytes} output bytes, received {byte_length} bytes"),
        ));
    }
    let buffer = unsafe { sys::iree_hal_buffer_view_buffer(output_view) };
    if buffer.is_null() {
        return Err(runtime_error(
            "OUTPUT_BUFFER",
            "output view has no backing buffer",
        ));
    }

    let mut raw_class_ids = vec![0_i32; expected_output_count];
    check_status("OUTPUT_MAP", unsafe {
        sys::iree_hal_buffer_map_read(
            buffer,
            0,
            raw_class_ids.as_mut_ptr().cast::<c_void>(),
            expected_bytes,
        )
    })?;
    let first = *raw_class_ids
        .first()
        .ok_or_else(|| runtime_error("OUTPUT_LENGTH", "NPU returned an empty class-ID vector"))?;
    if first < 0 || first as u32 >= class_count as u32 {
        return Err(runtime_error(
            "OUTPUT_CLASS_ID",
            format!("NPU returned class ID {first} outside 0..{class_count}"),
        ));
    }
    if raw_class_ids.iter().any(|&value| value != first) {
        return Err(runtime_error(
            "OUTPUT_CONSISTENCY",
            "NPU returned inconsistent class IDs across the fixture vector",
        ));
    }
    Ok(ClassId(first as u16))
}

fn string_view(value: &str) -> sys::iree_string_view_t {
    sys::iree_string_view_t {
        data: value.as_ptr().cast(),
        size: value.len(),
    }
}

fn string_pair(key: &str, value: &str) -> sys::iree_string_pair_t {
    let mut pair = unsafe { std::mem::zeroed::<sys::iree_string_pair_t>() };
    debug_assert_eq!(
        std::mem::size_of::<sys::iree_string_pair_t>(),
        2 * std::mem::size_of::<sys::iree_string_view_t>()
    );
    let first = (&mut pair as *mut sys::iree_string_pair_t).cast::<sys::iree_string_view_t>();
    unsafe {
        first.write(string_view(key));
        first.add(1).write(string_view(value));
    }
    pair
}

fn system_allocator() -> sys::iree_allocator_t {
    sys::iree_allocator_t {
        self_: std::ptr::null_mut(),
        ctl: Some(sys::iree_allocator_libc_ctl),
    }
}

fn check_status(stage: &'static str, status: sys::iree_status_t) -> Result<(), RuntimeError> {
    if status.is_null() {
        return Ok(());
    }
    let code = (status as usize) & 0x1f;
    unsafe { sys::iree_status_free(status) };
    Err(runtime_error(
        stage,
        format!("IREE runtime returned status code {code}"),
    ))
}

fn runtime_error(stage: &'static str, detail: impl Into<String>) -> RuntimeError {
    RuntimeError {
        stage,
        detail: detail.into(),
    }
}

fn read_phoenix_identity() -> Result<DeviceIdentity, RuntimeError> {
    let sysfs_device = Path::new("/sys/class/accel/accel0/device");
    let canonical = fs::canonicalize(sysfs_device).map_err(|error| {
        runtime_error(
            "SYSFS_IDENTITY",
            format!("cannot resolve NPU sysfs device: {error}"),
        )
    })?;
    let bdf = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| runtime_error("SYSFS_IDENTITY", "invalid PCI BDF in sysfs path"))?;
    let vendor_id = parse_hex_id(&canonical.join("vendor"))?;
    let device_id = parse_hex_id(&canonical.join("device"))?;
    let driver_path = fs::canonicalize(canonical.join("driver")).map_err(|error| {
        runtime_error("SYSFS_IDENTITY", format!("cannot resolve driver: {error}"))
    })?;
    let driver = driver_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| runtime_error("SYSFS_IDENTITY", "invalid driver symlink"))?;

    if bdf != PHOENIX_BDF
        || vendor_id != AMD_VENDOR_ID
        || device_id != PHOENIX_DEVICE_ID
        || driver != AMD_XDNA_DRIVER
        || !Path::new(PHOENIX_ACCEL_NODE).exists()
    {
        return Err(runtime_error(
            "SYSFS_IDENTITY",
            format!(
                "expected Phoenix {PHOENIX_BDF} 1022:1502 with amdxdna at {PHOENIX_ACCEL_NODE}; found {bdf} {vendor_id:04x}:{device_id:04x} driver={driver}"
            ),
        ));
    }

    Ok(DeviceIdentity {
        vendor_id,
        device_id,
        device_node: PHOENIX_ACCEL_NODE.to_owned(),
        architecture: "aie2".to_owned(),
        runtime_name: "IREE amdxdna".to_owned(),
        usable_rows: Some(PHOENIX_ROWS),
        usable_columns: Some(PHOENIX_COLUMNS),
    })
}

fn parse_hex_id(path: &Path) -> Result<u16, RuntimeError> {
    let value = fs::read_to_string(path).map_err(|error| {
        runtime_error(
            "SYSFS_IDENTITY",
            format!("cannot read {}: {error}", path.display()),
        )
    })?;
    u16::from_str_radix(value.trim().trim_start_matches("0x"), 16).map_err(|error| {
        runtime_error(
            "SYSFS_IDENTITY",
            format!("invalid PCI ID in {}: {error}", path.display()),
        )
    })
}
