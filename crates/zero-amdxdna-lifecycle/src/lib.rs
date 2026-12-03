#![forbid(unsafe_code)]

//! Host-only resource ownership and teardown model for the Linux amdxdna path.
//!
//! This is an in-memory model of dependencies observed in the pinned 6.18.66
//! driver. It performs no file operations, ioctls, mmap calls, firmware
//! operations or command submission. A future runtime can apply these rules
//! around real RAII handles.

use std::collections::{BTreeMap, BTreeSet};

use zero_amdxdna_abi::ert::{MAX_CONFIGURED_CUS, MAX_EXEC_ARG_BO_COUNT};
use zero_amdxdna_abi::uapi::AieMetadata;

/// Linux v6.18.66 Phoenix NPU1 device-memory window.
pub const PHOENIX_DEVICE_MEMORY_BASE: u64 = 0x0400_0000;
pub const PHOENIX_DEVICE_MEMORY_SIZE_BYTES: u64 = 64 * 1024 * 1024;
/// NPU1 `dev_mem_buf_shift = 15`: DEV BO addresses are 32 KiB aligned.
pub const PHOENIX_DEVICE_BUFFER_ALIGNMENT_BYTES: u64 = 1 << 15;
pub const PHOENIX_PAGE_SIZE_BYTES: u64 = 1 << 12;
pub const PHOENIX_HWCTX_LIMIT: usize = 6;
pub const PHOENIX_HWCTX_INTERNAL_COMMAND_BUFFER_COUNT: usize = 4;
pub const PHOENIX_HWCTX_INTERNAL_COMMAND_BUFFER_SIZE_BYTES: u64 = 4 * 1024;

/// Pure host-side heap plan. It does not allocate or map device memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceHeapPlan {
    pub requested_size_bytes: u64,
    pub page_aligned_size_bytes: u64,
    pub device_buffer_alignment_bytes: u64,
    pub internal_command_buffer_count: usize,
    pub internal_command_buffer_size_bytes: u64,
    /// Alignment-quantized capacity budget, not a reserved allocation.
    pub internal_command_buffer_alignment_budget_bytes: u64,
}

/// Pure host-side DEV BO size plan. Its address alignment is enforced by the
/// kernel allocator; this type only exposes the constraint to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceBufferPlan {
    pub requested_size_bytes: u64,
    pub page_aligned_size_bytes: u64,
    pub device_address_alignment_bytes: u64,
}

fn page_align(size: u64) -> Option<u64> {
    size.checked_add(PHOENIX_PAGE_SIZE_BYTES - 1)
        .map(|value| value & !(PHOENIX_PAGE_SIZE_BYTES - 1))
}

/// Validate the NPU1 heap capacity and expose the driver's hidden HWCTX
/// allocation budget. The kernel page-aligns the actual shared-memory object.
pub fn plan_device_heap(requested_size_bytes: u64) -> Result<DeviceHeapPlan, LifecycleError> {
    if requested_size_bytes == 0 || requested_size_bytes > PHOENIX_DEVICE_MEMORY_SIZE_BYTES {
        return Err(LifecycleError::InvalidDeviceHeapSize);
    }
    let page_aligned_size_bytes =
        page_align(requested_size_bytes).ok_or(LifecycleError::InvalidDeviceHeapSize)?;
    if page_aligned_size_bytes > PHOENIX_DEVICE_MEMORY_SIZE_BYTES {
        return Err(LifecycleError::InvalidDeviceHeapSize);
    }

    Ok(DeviceHeapPlan {
        requested_size_bytes,
        page_aligned_size_bytes,
        device_buffer_alignment_bytes: PHOENIX_DEVICE_BUFFER_ALIGNMENT_BYTES,
        internal_command_buffer_count: PHOENIX_HWCTX_INTERNAL_COMMAND_BUFFER_COUNT,
        internal_command_buffer_size_bytes: PHOENIX_HWCTX_INTERNAL_COMMAND_BUFFER_SIZE_BYTES,
        internal_command_buffer_alignment_budget_bytes:
            PHOENIX_HWCTX_INTERNAL_COMMAND_BUFFER_COUNT as u64
                * PHOENIX_DEVICE_BUFFER_ALIGNMENT_BYTES,
    })
}

/// Validate one DEV BO request against a planned heap. This models size
/// rounding and capacity checks, not the driver's actual drm_mm allocation.
pub fn plan_device_buffer(
    requested_size_bytes: u64,
    heap_size_bytes: u64,
) -> Result<DeviceBufferPlan, LifecycleError> {
    if requested_size_bytes == 0 {
        return Err(LifecycleError::InvalidDeviceBufferSize);
    }
    let heap =
        plan_device_heap(heap_size_bytes).map_err(|_| LifecycleError::InvalidDeviceHeapSize)?;
    let page_aligned_size_bytes =
        page_align(requested_size_bytes).ok_or(LifecycleError::InvalidDeviceBufferSize)?;
    if page_aligned_size_bytes > heap.page_aligned_size_bytes {
        return Err(LifecycleError::InvalidDeviceBufferSize);
    }

    Ok(DeviceBufferPlan {
        requested_size_bytes,
        page_aligned_size_bytes,
        device_address_alignment_bytes: PHOENIX_DEVICE_BUFFER_ALIGNMENT_BYTES,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId(u64);

impl ResourceId {
    pub fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    DeviceSession,
    DeviceHeap,
    HeapMapping,
    DeviceBuffer,
    InstructionBuffer,
    HardwareContext,
    CommandBuffer,
    ArgumentBuffer,
    SubmittedJob,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceState {
    Active,
    Quiescing,
    Destroyed,
    InFlight,
    Completed,
    Canceled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleError {
    ResourceNotFound,
    WrongResourceKind,
    ResourceNotActive,
    InvalidState,
    InvalidDependencySet,
    DuplicateDependency,
    AieMetadataUnavailable,
    InvalidAieMetadata,
    InvalidDeviceHeapSize,
    InvalidDeviceBufferSize,
    InvalidNumTiles,
    CrossDeviceResource,
    IncompatibleHeapMapping,
    DeviceHeapAlreadyExists,
    TooManyConfiguredCus,
    TooManyArguments,
    ContextNotConfigured,
    JobStillInFlight,
    ContextMustBeDestroyed,
    HasDependents,
    ResourceIdExhausted,
}

#[derive(Clone, Debug)]
struct Node {
    kind: ResourceKind,
    state: ResourceState,
    device: ResourceId,
    dependencies: BTreeSet<ResourceId>,
    metadata: Option<AieMetadata>,
    num_cols: Option<u32>,
}

#[derive(Debug)]
pub struct ResourceLedger {
    next_id: u64,
    nodes: BTreeMap<ResourceId, Node>,
}

impl Default for ResourceLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceLedger {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            nodes: BTreeMap::new(),
        }
    }

    fn allocate_id(&mut self) -> Result<ResourceId, LifecycleError> {
        let id = ResourceId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(LifecycleError::ResourceIdExhausted)?;
        Ok(id)
    }

    fn node(&self, id: ResourceId) -> Result<&Node, LifecycleError> {
        self.nodes.get(&id).ok_or(LifecycleError::ResourceNotFound)
    }

    fn require_kind(
        &self,
        id: ResourceId,
        expected: ResourceKind,
    ) -> Result<&Node, LifecycleError> {
        let node = self.node(id)?;
        if node.kind != expected {
            return Err(LifecycleError::WrongResourceKind);
        }
        Ok(node)
    }

    fn require_active(
        &self,
        id: ResourceId,
        expected: ResourceKind,
    ) -> Result<&Node, LifecycleError> {
        let node = self.require_kind(id, expected)?;
        if node.state != ResourceState::Active {
            return Err(LifecycleError::ResourceNotActive);
        }
        Ok(node)
    }

    fn insert_child(
        &mut self,
        kind: ResourceKind,
        state: ResourceState,
        device: ResourceId,
        dependencies: impl IntoIterator<Item = ResourceId>,
    ) -> Result<ResourceId, LifecycleError> {
        let dependencies: BTreeSet<_> = dependencies.into_iter().collect();
        if dependencies.is_empty() {
            return Err(LifecycleError::InvalidDependencySet);
        }
        for dependency in &dependencies {
            let parent = self.node(*dependency)?;
            if parent.device != device {
                return Err(LifecycleError::CrossDeviceResource);
            }
            if parent.state != ResourceState::Active {
                return Err(LifecycleError::ResourceNotActive);
            }
        }

        let id = self.allocate_id()?;
        self.nodes.insert(
            id,
            Node {
                kind,
                state,
                device,
                dependencies,
                metadata: None,
                num_cols: None,
            },
        );
        Ok(id)
    }

    pub fn open_device_session(&mut self) -> Result<ResourceId, LifecycleError> {
        let id = self.allocate_id()?;
        self.nodes.insert(
            id,
            Node {
                kind: ResourceKind::DeviceSession,
                state: ResourceState::Active,
                device: id,
                dependencies: BTreeSet::new(),
                metadata: None,
                num_cols: None,
            },
        );
        Ok(id)
    }

    /// Record verified device metadata (from initialization or GET_INFO).
    /// The 6.18.66 AIE2 context path requires core.row_count to be populated.
    pub fn record_aie_metadata(
        &mut self,
        device: ResourceId,
        metadata: AieMetadata,
    ) -> Result<(), LifecycleError> {
        if metadata.col_size == 0
            || metadata.cols == 0
            || metadata.core.row_count == 0
            || metadata.rows == 0
        {
            return Err(LifecycleError::InvalidAieMetadata);
        }

        // AIE tile-row regions must fit inside the reported array and must
        // not overlap. Zero-row regions are permitted for other variants.
        let regions = [
            (metadata.shim.row_start, metadata.shim.row_count),
            (metadata.mem.row_start, metadata.mem.row_count),
            (metadata.core.row_start, metadata.core.row_count),
        ];
        for (index, (start, count)) in regions.iter().copied().enumerate() {
            if count == 0 {
                continue;
            }
            let end = u32::from(start) + u32::from(count);
            if end > u32::from(metadata.rows) {
                return Err(LifecycleError::InvalidAieMetadata);
            }
            for (other_start, other_count) in regions.iter().copied().skip(index + 1) {
                if other_count == 0 {
                    continue;
                }
                let other_end = u32::from(other_start) + u32::from(other_count);
                if u32::from(start) < other_end && u32::from(other_start) < end {
                    return Err(LifecycleError::InvalidAieMetadata);
                }
            }
        }
        let node = self
            .nodes
            .get_mut(&device)
            .ok_or(LifecycleError::ResourceNotFound)?;
        if node.kind != ResourceKind::DeviceSession {
            return Err(LifecycleError::WrongResourceKind);
        }
        if node.state != ResourceState::Active {
            return Err(LifecycleError::ResourceNotActive);
        }
        node.metadata = Some(metadata);
        Ok(())
    }

    /// Convert CreateHwctx.num_tiles into the selected column count using the
    /// metadata-derived core row count used by aie2_hwctx_col_list().
    pub fn validate_num_tiles(
        &self,
        device: ResourceId,
        num_tiles: u32,
    ) -> Result<u32, LifecycleError> {
        let metadata = self
            .node(device)?
            .metadata
            .ok_or(LifecycleError::AieMetadataUnavailable)?;
        let core_rows = u32::from(metadata.core.row_count);
        if num_tiles == 0 || core_rows == 0 || num_tiles % core_rows != 0 {
            return Err(LifecycleError::InvalidNumTiles);
        }
        let num_cols = num_tiles / core_rows;
        if num_cols == 0 || num_cols > u32::from(metadata.cols) {
            return Err(LifecycleError::InvalidNumTiles);
        }
        Ok(num_cols)
    }

    pub fn create_device_heap(&mut self, device: ResourceId) -> Result<ResourceId, LifecycleError> {
        self.require_active(device, ResourceKind::DeviceSession)?;
        if self
            .nodes
            .values()
            .any(|node| node.kind == ResourceKind::DeviceHeap && node.device == device)
        {
            return Err(LifecycleError::DeviceHeapAlreadyExists);
        }
        self.insert_child(
            ResourceKind::DeviceHeap,
            ResourceState::Active,
            device,
            [device],
        )
    }

    pub fn map_device_heap(&mut self, heap: ResourceId) -> Result<ResourceId, LifecycleError> {
        let device = self.require_active(heap, ResourceKind::DeviceHeap)?.device;
        self.insert_child(
            ResourceKind::HeapMapping,
            ResourceState::Active,
            device,
            [heap],
        )
    }

    pub fn create_device_buffer(
        &mut self,
        mapping: ResourceId,
    ) -> Result<ResourceId, LifecycleError> {
        let device = self
            .require_active(mapping, ResourceKind::HeapMapping)?
            .device;
        self.insert_child(
            ResourceKind::DeviceBuffer,
            ResourceState::Active,
            device,
            [mapping],
        )
    }

    /// Create a logical DEV BO lease for ctrlcode/instruction bytes in the mapped heap.
    pub fn create_instruction_buffer(
        &mut self,
        mapping: ResourceId,
    ) -> Result<ResourceId, LifecycleError> {
        let device = self
            .require_active(mapping, ResourceKind::HeapMapping)?
            .device;
        self.insert_child(
            ResourceKind::InstructionBuffer,
            ResourceState::Active,
            device,
            [mapping],
        )
    }

    pub fn create_hardware_context(
        &mut self,
        mapping: ResourceId,
        num_tiles: u32,
    ) -> Result<ResourceId, LifecycleError> {
        let device = self
            .require_active(mapping, ResourceKind::HeapMapping)?
            .device;
        let num_cols = self.validate_num_tiles(device, num_tiles)?;
        let context = self.insert_child(
            ResourceKind::HardwareContext,
            ResourceState::Active,
            device,
            [mapping],
        )?;
        self.nodes
            .get_mut(&context)
            .ok_or(LifecycleError::ResourceNotFound)?
            .num_cols = Some(num_cols);
        Ok(context)
    }

    pub fn context_columns(&self, context: ResourceId) -> Result<u32, LifecycleError> {
        self.require_kind(context, ResourceKind::HardwareContext)?
            .num_cols
            .ok_or(LifecycleError::InvalidState)
    }

    /// Retain a DEV BO referenced by one configured CU's PDI entry.
    pub fn attach_cu_pdi(
        &mut self,
        context: ResourceId,
        pdi_buffer: ResourceId,
    ) -> Result<(), LifecycleError> {
        let (device, mapping, current_cus, already_attached) = {
            let ctx = self.require_active(context, ResourceKind::HardwareContext)?;
            let mapping = ctx
                .dependencies
                .iter()
                .find(|id| {
                    self.nodes
                        .get(*id)
                        .is_some_and(|node| node.kind == ResourceKind::HeapMapping)
                })
                .copied()
                .ok_or(LifecycleError::InvalidDependencySet)?;
            let current_cus = ctx
                .dependencies
                .iter()
                .filter(|id| {
                    self.nodes
                        .get(*id)
                        .is_some_and(|node| node.kind == ResourceKind::DeviceBuffer)
                })
                .count();
            (
                ctx.device,
                mapping,
                current_cus,
                ctx.dependencies.contains(&pdi_buffer),
            )
        };

        let pdi = self.require_active(pdi_buffer, ResourceKind::DeviceBuffer)?;
        if pdi.device != device {
            return Err(LifecycleError::CrossDeviceResource);
        }
        if !pdi.dependencies.contains(&mapping) {
            return Err(LifecycleError::IncompatibleHeapMapping);
        }
        if already_attached {
            return Err(LifecycleError::DuplicateDependency);
        }
        if current_cus >= MAX_CONFIGURED_CUS as usize {
            return Err(LifecycleError::TooManyConfiguredCus);
        }

        self.nodes
            .get_mut(&context)
            .ok_or(LifecycleError::ResourceNotFound)?
            .dependencies
            .insert(pdi_buffer);
        Ok(())
    }

    pub fn create_command_buffer(
        &mut self,
        device: ResourceId,
    ) -> Result<ResourceId, LifecycleError> {
        self.require_active(device, ResourceKind::DeviceSession)?;
        self.insert_child(
            ResourceKind::CommandBuffer,
            ResourceState::Active,
            device,
            [device],
        )
    }

    /// Model a SHMEM argument BO. Device-backed arguments use DeviceBuffer.
    pub fn create_argument_buffer(
        &mut self,
        device: ResourceId,
    ) -> Result<ResourceId, LifecycleError> {
        self.require_active(device, ResourceKind::DeviceSession)?;
        self.insert_child(
            ResourceKind::ArgumentBuffer,
            ResourceState::Active,
            device,
            [device],
        )
    }

    /// Create one job lease retaining its context, command BO and argument BOs.
    pub fn submit_job(
        &mut self,
        context: ResourceId,
        command: ResourceId,
        arguments: &[ResourceId],
    ) -> Result<ResourceId, LifecycleError> {
        if arguments.len() > MAX_EXEC_ARG_BO_COUNT as usize {
            return Err(LifecycleError::TooManyArguments);
        }
        let context_node = self.require_active(context, ResourceKind::HardwareContext)?;
        let device = context_node.device;
        let configured_cus = context_node
            .dependencies
            .iter()
            .filter(|id| {
                self.nodes
                    .get(*id)
                    .is_some_and(|node| node.kind == ResourceKind::DeviceBuffer)
            })
            .count();
        if configured_cus == 0 {
            return Err(LifecycleError::ContextNotConfigured);
        }
        let command_node = self.require_active(command, ResourceKind::CommandBuffer)?;
        if command_node.device != device {
            return Err(LifecycleError::CrossDeviceResource);
        }

        let mut dependencies = vec![context, command];
        for argument in arguments {
            let node = self.node(*argument)?;
            if node.device != device {
                return Err(LifecycleError::CrossDeviceResource);
            }
            if node.state != ResourceState::Active {
                return Err(LifecycleError::ResourceNotActive);
            }
            if !matches!(
                node.kind,
                ResourceKind::DeviceBuffer
                    | ResourceKind::InstructionBuffer
                    | ResourceKind::ArgumentBuffer
            ) {
                return Err(LifecycleError::WrongResourceKind);
            }
            dependencies.push(*argument);
        }

        self.insert_child(
            ResourceKind::SubmittedJob,
            ResourceState::InFlight,
            device,
            dependencies,
        )
    }

    pub fn complete_job(&mut self, job: ResourceId) -> Result<(), LifecycleError> {
        let node = self
            .nodes
            .get_mut(&job)
            .ok_or(LifecycleError::ResourceNotFound)?;
        if node.kind != ResourceKind::SubmittedJob {
            return Err(LifecycleError::WrongResourceKind);
        }
        if node.state != ResourceState::InFlight {
            return Err(LifecycleError::InvalidState);
        }
        node.state = ResourceState::Completed;
        Ok(())
    }

    /// Stop new submissions before invoking the driver's context-destroy path.
    pub fn begin_context_teardown(&mut self, context: ResourceId) -> Result<(), LifecycleError> {
        let node = self
            .nodes
            .get_mut(&context)
            .ok_or(LifecycleError::ResourceNotFound)?;
        if node.kind != ResourceKind::HardwareContext {
            return Err(LifecycleError::WrongResourceKind);
        }
        if node.state != ResourceState::Active {
            return Err(LifecycleError::InvalidState);
        }
        node.state = ResourceState::Quiescing;
        Ok(())
    }

    /// Call only after DESTROY_HWCTX returns successfully. The pinned driver
    /// drains/cancels submitted jobs before the ioctl completes.
    pub fn confirm_context_teardown(&mut self, context: ResourceId) -> Result<(), LifecycleError> {
        let node = self.require_kind(context, ResourceKind::HardwareContext)?;
        if node.state != ResourceState::Quiescing {
            return Err(LifecycleError::InvalidState);
        }

        for node in self.nodes.values_mut() {
            if node.kind == ResourceKind::SubmittedJob
                && node.dependencies.contains(&context)
                && node.state == ResourceState::InFlight
            {
                node.state = ResourceState::Canceled;
            }
        }

        self.nodes
            .get_mut(&context)
            .ok_or(LifecycleError::ResourceNotFound)?
            .state = ResourceState::Destroyed;
        Ok(())
    }

    pub fn state(&self, id: ResourceId) -> Result<ResourceState, LifecycleError> {
        Ok(self.node(id)?.state)
    }

    pub fn resource_count(&self) -> usize {
        self.nodes.len()
    }

    /// Release only after every dependent lease has been released.
    pub fn release(&mut self, id: ResourceId) -> Result<(), LifecycleError> {
        let node = self.node(id)?;
        if node.kind == ResourceKind::HardwareContext && node.state != ResourceState::Destroyed {
            return Err(LifecycleError::ContextMustBeDestroyed);
        }
        if node.kind == ResourceKind::SubmittedJob && node.state == ResourceState::InFlight {
            return Err(LifecycleError::JobStillInFlight);
        }
        if self
            .nodes
            .values()
            .any(|child| child.dependencies.contains(&id))
        {
            return Err(LifecycleError::HasDependents);
        }
        self.nodes.remove(&id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        ledger: ResourceLedger,
        device: ResourceId,
        heap: ResourceId,
        mapping: ResourceId,
        pdi: ResourceId,
        instruction: ResourceId,
        context: ResourceId,
        command: ResourceId,
        argument: ResourceId,
    }

    fn sample_metadata() -> AieMetadata {
        AieMetadata {
            col_size: 504,
            cols: 5,
            rows: 6,
            version: zero_amdxdna_abi::uapi::AieVersion { major: 1, minor: 1 },
            core: zero_amdxdna_abi::uapi::AieTileMetadata {
                row_count: 4,
                row_start: 2,
                dma_channel_count: 2,
                lock_count: 16,
                event_reg_count: 4,
                pad: [0; 3],
            },
            mem: zero_amdxdna_abi::uapi::AieTileMetadata {
                row_count: 1,
                row_start: 1,
                dma_channel_count: 6,
                lock_count: 64,
                event_reg_count: 6,
                pad: [0; 3],
            },
            shim: zero_amdxdna_abi::uapi::AieTileMetadata {
                row_count: 1,
                row_start: 0,
                dma_channel_count: 2,
                lock_count: 16,
                event_reg_count: 4,
                pad: [0; 3],
            },
        }
    }

    fn fixture() -> Fixture {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        let heap = ledger.create_device_heap(device).unwrap();
        let mapping = ledger.map_device_heap(heap).unwrap();
        ledger
            .record_aie_metadata(device, sample_metadata())
            .unwrap();
        let pdi = ledger.create_device_buffer(mapping).unwrap();
        let instruction = ledger.create_instruction_buffer(mapping).unwrap();
        let context = ledger.create_hardware_context(mapping, 16).unwrap();
        ledger.attach_cu_pdi(context, pdi).unwrap();
        let command = ledger.create_command_buffer(device).unwrap();
        let argument = ledger.create_argument_buffer(device).unwrap();
        Fixture {
            ledger,
            device,
            heap,
            mapping,
            pdi,
            instruction,
            context,
            command,
            argument,
        }
    }

    #[test]
    fn plans_phoenix_heap_with_kernel_alignment_and_internal_context_budget() {
        let plan = plan_device_heap(PHOENIX_DEVICE_MEMORY_SIZE_BYTES).unwrap();
        assert_eq!(plan.page_aligned_size_bytes, 64 * 1024 * 1024);
        assert_eq!(plan.device_buffer_alignment_bytes, 32 * 1024);
        assert_eq!(plan.internal_command_buffer_count, 4);
        assert_eq!(plan.internal_command_buffer_size_bytes, 4 * 1024);
        assert_eq!(
            plan.internal_command_buffer_alignment_budget_bytes,
            4 * 32 * 1024
        );
        assert_eq!(
            plan_device_heap(PHOENIX_DEVICE_MEMORY_SIZE_BYTES + 1),
            Err(LifecycleError::InvalidDeviceHeapSize)
        );
        assert_eq!(
            plan_device_heap(0),
            Err(LifecycleError::InvalidDeviceHeapSize)
        );
    }

    #[test]
    fn plans_dev_bo_page_rounding_and_heap_capacity() {
        let plan = plan_device_buffer(4097, 64 * 1024 * 1024).unwrap();
        assert_eq!(plan.page_aligned_size_bytes, 8192);
        assert_eq!(plan.device_address_alignment_bytes, 32 * 1024);
        assert_eq!(
            plan_device_buffer(0, 64 * 1024 * 1024),
            Err(LifecycleError::InvalidDeviceBufferSize)
        );
        assert_eq!(
            plan_device_buffer(64 * 1024 * 1024 + 1, 64 * 1024 * 1024),
            Err(LifecycleError::InvalidDeviceBufferSize)
        );
        assert_eq!(
            plan_device_buffer(4096, 4096),
            Ok(DeviceBufferPlan {
                requested_size_bytes: 4096,
                page_aligned_size_bytes: 4096,
                device_address_alignment_bytes: 32 * 1024,
            })
        );
    }

    #[test]
    fn hardware_context_requires_verified_metadata_first() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        let heap = ledger.create_device_heap(device).unwrap();
        let mapping = ledger.map_device_heap(heap).unwrap();
        assert_eq!(
            ledger.create_hardware_context(mapping, 16),
            Err(LifecycleError::AieMetadataUnavailable)
        );
        ledger
            .record_aie_metadata(device, sample_metadata())
            .unwrap();
        let context = ledger.create_hardware_context(mapping, 16).unwrap();
        assert_eq!(ledger.context_columns(context), Ok(4));
    }

    #[test]
    fn validates_create_hwctx_tile_geometry_from_aie_metadata() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        ledger
            .record_aie_metadata(device, sample_metadata())
            .unwrap();
        assert_eq!(ledger.validate_num_tiles(device, 16), Ok(4));
        assert_eq!(ledger.validate_num_tiles(device, 20), Ok(5));
        assert_eq!(
            ledger.validate_num_tiles(device, 24),
            Err(LifecycleError::InvalidNumTiles)
        );
        assert_eq!(
            ledger.validate_num_tiles(device, 15),
            Err(LifecycleError::InvalidNumTiles)
        );
        assert_eq!(
            ledger.validate_num_tiles(device, 28),
            Err(LifecycleError::InvalidNumTiles)
        );
        assert_eq!(
            ledger.validate_num_tiles(device, 0),
            Err(LifecycleError::InvalidNumTiles)
        );
    }

    #[test]
    fn rejects_metadata_without_core_rows_or_columns() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        let mut metadata = sample_metadata();
        metadata.core.row_count = 0;
        assert_eq!(
            ledger.record_aie_metadata(device, metadata),
            Err(LifecycleError::InvalidAieMetadata)
        );

        let mut metadata = sample_metadata();
        metadata.col_size = 0;
        assert_eq!(
            ledger.record_aie_metadata(device, metadata),
            Err(LifecycleError::InvalidAieMetadata)
        );
    }

    #[test]
    fn rejects_metadata_with_overlapping_or_out_of_bounds_tile_rows() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();

        let mut overlapping = sample_metadata();
        overlapping.mem.row_start = 2;
        assert_eq!(
            ledger.record_aie_metadata(device, overlapping),
            Err(LifecycleError::InvalidAieMetadata)
        );

        let mut out_of_bounds = sample_metadata();
        out_of_bounds.core.row_start = 3;
        assert_eq!(
            ledger.record_aie_metadata(device, out_of_bounds),
            Err(LifecycleError::InvalidAieMetadata)
        );
    }

    #[test]
    fn successful_job_and_reverse_teardown_order() {
        let mut f = fixture();
        let job = f
            .ledger
            .submit_job(f.context, f.command, &[f.instruction, f.argument])
            .unwrap();

        assert_eq!(
            f.ledger.release(f.command),
            Err(LifecycleError::HasDependents)
        );
        assert_eq!(
            f.ledger.release(f.argument),
            Err(LifecycleError::HasDependents)
        );
        assert_eq!(f.ledger.release(f.pdi), Err(LifecycleError::HasDependents));
        assert_eq!(
            f.ledger.release(f.instruction),
            Err(LifecycleError::HasDependents)
        );
        assert_eq!(
            f.ledger.release(f.mapping),
            Err(LifecycleError::HasDependents)
        );

        f.ledger.complete_job(job).unwrap();
        f.ledger.release(job).unwrap();
        f.ledger.begin_context_teardown(f.context).unwrap();
        f.ledger.confirm_context_teardown(f.context).unwrap();
        f.ledger.release(f.context).unwrap();
        f.ledger.release(f.pdi).unwrap();
        f.ledger.release(f.instruction).unwrap();
        f.ledger.release(f.argument).unwrap();
        f.ledger.release(f.command).unwrap();
        f.ledger.release(f.mapping).unwrap();
        f.ledger.release(f.heap).unwrap();
        f.ledger.release(f.device).unwrap();
        assert_eq!(f.ledger.resource_count(), 0);
    }

    #[test]
    fn context_teardown_cancels_inflight_jobs_and_blocks_new_submissions() {
        let mut f = fixture();
        let job = f
            .ledger
            .submit_job(f.context, f.command, &[f.instruction, f.argument])
            .unwrap();
        f.ledger.begin_context_teardown(f.context).unwrap();

        assert_eq!(
            f.ledger.submit_job(f.context, f.command, &[]),
            Err(LifecycleError::ResourceNotActive)
        );
        assert_eq!(
            f.ledger.release(f.context),
            Err(LifecycleError::ContextMustBeDestroyed)
        );

        f.ledger.confirm_context_teardown(f.context).unwrap();
        assert_eq!(f.ledger.state(job), Ok(ResourceState::Canceled));
        f.ledger.release(job).unwrap();
        f.ledger.release(f.context).unwrap();
    }

    #[test]
    fn rejects_submission_before_a_cu_pdi_is_configured() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        let heap = ledger.create_device_heap(device).unwrap();
        let mapping = ledger.map_device_heap(heap).unwrap();
        ledger
            .record_aie_metadata(device, sample_metadata())
            .unwrap();
        let context = ledger.create_hardware_context(mapping, 16).unwrap();
        let command = ledger.create_command_buffer(device).unwrap();

        assert_eq!(
            ledger.submit_job(context, command, &[]),
            Err(LifecycleError::ContextNotConfigured)
        );
    }

    #[test]
    fn instruction_buffer_is_retained_by_the_submitted_job() {
        let mut f = fixture();
        let job = f
            .ledger
            .submit_job(f.context, f.command, &[f.instruction])
            .unwrap();
        assert_eq!(
            f.ledger.release(f.instruction),
            Err(LifecycleError::HasDependents)
        );
        f.ledger.complete_job(job).unwrap();
        f.ledger.release(job).unwrap();
        f.ledger.release(f.instruction).unwrap();
    }

    #[test]
    fn in_flight_job_cannot_be_released() {
        let mut f = fixture();
        let job = f
            .ledger
            .submit_job(f.context, f.command, &[f.argument])
            .unwrap();
        assert_eq!(f.ledger.release(job), Err(LifecycleError::JobStillInFlight));
    }

    #[test]
    fn heap_mapping_and_pdi_cannot_be_released_while_context_uses_them() {
        let mut f = fixture();
        assert_eq!(f.ledger.release(f.pdi), Err(LifecycleError::HasDependents));
        assert_eq!(
            f.ledger.release(f.mapping),
            Err(LifecycleError::HasDependents)
        );
        assert_eq!(f.ledger.release(f.heap), Err(LifecycleError::HasDependents));
    }

    #[test]
    fn one_device_heap_is_allowed_per_drm_client() {
        let mut f = fixture();
        assert_eq!(
            f.ledger.create_device_heap(f.device),
            Err(LifecycleError::DeviceHeapAlreadyExists)
        );
    }

    #[test]
    fn rejects_cross_device_job_resources() {
        let mut f = fixture();
        let other_device = f.ledger.open_device_session().unwrap();
        let other_command = f.ledger.create_command_buffer(other_device).unwrap();
        assert_eq!(
            f.ledger.submit_job(f.context, other_command, &[]),
            Err(LifecycleError::CrossDeviceResource)
        );
    }

    #[test]
    fn enforces_argument_bo_count_limit() {
        let mut f = fixture();
        let too_many = vec![f.argument; MAX_EXEC_ARG_BO_COUNT as usize + 1];
        assert_eq!(
            f.ledger.submit_job(f.context, f.command, &too_many),
            Err(LifecycleError::TooManyArguments)
        );
    }

    #[test]
    fn enforces_maximum_configured_cu_count() {
        let mut f = fixture();
        for _ in 1..MAX_CONFIGURED_CUS {
            let buffer = f.ledger.create_device_buffer(f.mapping).unwrap();
            f.ledger.attach_cu_pdi(f.context, buffer).unwrap();
        }
        let extra = f.ledger.create_device_buffer(f.mapping).unwrap();
        assert_eq!(
            f.ledger.attach_cu_pdi(f.context, extra),
            Err(LifecycleError::TooManyConfiguredCus)
        );
    }

    #[test]
    fn rejects_wrong_resource_kinds() {
        let mut ledger = ResourceLedger::new();
        let device = ledger.open_device_session().unwrap();
        assert_eq!(
            ledger.map_device_heap(device),
            Err(LifecycleError::WrongResourceKind)
        );
    }

    #[test]
    fn completed_jobs_remain_completed_after_context_teardown() {
        let mut f = fixture();
        let job = f
            .ledger
            .submit_job(f.context, f.command, &[f.argument])
            .unwrap();
        f.ledger.complete_job(job).unwrap();
        f.ledger.begin_context_teardown(f.context).unwrap();
        f.ledger.confirm_context_teardown(f.context).unwrap();
        assert_eq!(f.ledger.state(job), Ok(ResourceState::Completed));
        f.ledger.release(job).unwrap();
        f.ledger.release(f.context).unwrap();
    }
}
