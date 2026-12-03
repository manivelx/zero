#![forbid(unsafe_code)]

//! Source-pinned AIE2 firmware CU-configuration encoding.
//!
//! This module only encodes the per-CU words constructed by Linux v6.18.66
//! `aie2_config_cu()`. It does not load a PDI or communicate with firmware.

/// Maximum number of CUs accepted by the Linux v6.18.66 AIE2 firmware request.
pub const MAX_NUM_CUS: usize = 32;
/// NPU1 DEV BO addresses are encoded in 32 KiB units.
pub const CU_PDI_ADDRESS_SHIFT: u32 = 15;
/// Firmware request field containing the shifted PDI device address.
pub const CU_PDI_ADDRESS_MASK: u32 = 0x0001_ffff;
/// Firmware request field containing the CU function index.
pub const CU_FUNCTION_SHIFT: u32 = 17;
pub const CU_FUNCTION_MASK: u32 = 0x01fe_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CuConfig {
    /// Device address returned for the PDI's AMDXDNA_BO_DEV allocation.
    pub pdi_device_address: u64,
    pub function: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CuConfigError {
    EmptyConfiguration,
    TooManyCus,
    MisalignedPdiAddress,
    PdiAddressOutOfRange,
}

impl std::fmt::Display for CuConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyConfiguration => write!(f, "at least one CU must be configured"),
            Self::TooManyCus => write!(f, "CU count exceeds the AIE2 limit of {MAX_NUM_CUS}"),
            Self::MisalignedPdiAddress => {
                write!(f, "PDI device address is not 32 KiB aligned")
            }
            Self::PdiAddressOutOfRange => {
                write!(
                    f,
                    "shifted PDI device address does not fit the 17-bit firmware field"
                )
            }
        }
    }
}

impl std::error::Error for CuConfigError {}

/// Encode one firmware `config_cu_req.cfgs[]` word.
///
/// Linux v6.18.66 computes:
/// `FIELD_PREP(AIE2_MSG_CFG_CU_PDI_ADDR, dev_addr >> 15)`
/// combined with `FIELD_PREP(AIE2_MSG_CFG_CU_FUNC, cu_func)`.
pub fn encode_cu_config(config: CuConfig) -> Result<u32, CuConfigError> {
    let alignment = 1_u64 << CU_PDI_ADDRESS_SHIFT;
    if config.pdi_device_address % alignment != 0 {
        return Err(CuConfigError::MisalignedPdiAddress);
    }

    let shifted_address = config.pdi_device_address >> CU_PDI_ADDRESS_SHIFT;
    if shifted_address > u64::from(CU_PDI_ADDRESS_MASK) {
        return Err(CuConfigError::PdiAddressOutOfRange);
    }

    Ok((shifted_address as u32 & CU_PDI_ADDRESS_MASK)
        | ((u32::from(config.function) << CU_FUNCTION_SHIFT) & CU_FUNCTION_MASK))
}

/// Encode a non-empty firmware CU list, enforcing the driver's 32-CU limit.
pub fn encode_cu_config_list(configs: &[CuConfig]) -> Result<Vec<u32>, CuConfigError> {
    if configs.is_empty() {
        return Err(CuConfigError::EmptyConfiguration);
    }
    if configs.len() > MAX_NUM_CUS {
        return Err(CuConfigError::TooManyCus);
    }

    configs.iter().copied().map(encode_cu_config).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_pdi_device_address_in_32k_units_and_function() {
        let word = encode_cu_config(CuConfig {
            pdi_device_address: 0x0400_0000,
            function: 2,
        })
        .unwrap();

        assert_eq!(word, 0x0004_0800);
        assert_eq!(word & CU_PDI_ADDRESS_MASK, 0x800);
        assert_eq!((word & CU_FUNCTION_MASK) >> CU_FUNCTION_SHIFT, 2);
    }

    #[test]
    fn rejects_misaligned_or_unrepresentable_pdi_address() {
        assert_eq!(
            encode_cu_config(CuConfig {
                pdi_device_address: 0x0400_0001,
                function: 0,
            }),
            Err(CuConfigError::MisalignedPdiAddress)
        );
        assert_eq!(
            encode_cu_config(CuConfig {
                pdi_device_address: 0x1_0000_0000,
                function: 0,
            }),
            Err(CuConfigError::PdiAddressOutOfRange)
        );
    }

    #[test]
    fn enforces_firmware_cu_count_limits() {
        assert_eq!(
            encode_cu_config_list(&[]),
            Err(CuConfigError::EmptyConfiguration)
        );

        let configs = vec![
            CuConfig {
                pdi_device_address: 0x0400_0000,
                function: 0,
            };
            MAX_NUM_CUS
        ];
        assert_eq!(encode_cu_config_list(&configs).unwrap().len(), MAX_NUM_CUS);

        let too_many = vec![
            CuConfig {
                pdi_device_address: 0x0400_0000,
                function: 0,
            };
            MAX_NUM_CUS + 1
        ];
        assert_eq!(
            encode_cu_config_list(&too_many),
            Err(CuConfigError::TooManyCus)
        );
    }
}
