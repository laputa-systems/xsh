# Creates the process VM and its GIC v3 device, then round-trips one GIC
# distributor, redistributor and ICC register through the darwin.hv_gic_*_reg
# operations. Exits 77 when Hypervisor.framework, the hypervisor entitlement
# or the GIC v3 device is unavailable; on a host without the device the
# accessor must fail with the unsupported facet.

const DISTRIBUTOR_BASE = 536870912
const REDISTRIBUTOR_BASE = 553648128
const GICD_CTLR = 0
const GICD_IROUTER32 = 24832
const GICR_ISENABLER0 = 65792
const GICR_ISENABLER0_PPI27 = 134217728
const ICC_PMR_EL1 = 49712
const ICC_PMR_MAX = 240

proc main() [process, error] {
  let vm = match darwin.hv_vm_create() {
    Ok(vm) => vm
    Err(.Denied {..}) => {
      print "darwin-hv-gic: denied"
      exit 77
    }
    Err(.Unsupported {..}) => {
      print "darwin-hv-gic: unsupported"
      exit 77
    }
    Err(other) => { return Err(other) }
  }
  defer { let _ = darwin.hv_vm_destroy(vm) }
  match darwin.hv_gic_config() {
    Ok(_) => {}
    Err(.Unsupported {..}) => {
      match darwin.hv_gic_get_distributor_reg(GICD_CTLR) {
        Err(.Unsupported {..}) => {}
        Err(other) => { fail f"a host without a GIC v3 device reported {other.message}" }
        Ok(_) => { fail "a host without a GIC v3 device returned a distributor register" }
      }
      print "darwin-hv-gic: unsupported"
      exit 77
    }
    Err(other) => { return Err(other) }
  }
  darwin.hv_gic_create(vm, DISTRIBUTOR_BASE, REDISTRIBUTOR_BASE)
  let vcpu = darwin.hv_vcpu_create(vm)?
  defer { let _ = darwin.hv_vcpu_destroy(vcpu) }
  # Hypervisor.framework resolves the vCPU's redistributor through the affinity
  # in MPIDR_EL1; until it is set, redistributor access is denied (0xfae94007).
  darwin.hv_set_sys_reg(vcpu, .MpidrEl1, 2147483648)

  # Distributor: GICD_CTLR accepts a write of its current value and the
  # 64-bit IROUTER at 0x6100 round-trips a changed affinity byte.
  let ctlr = darwin.hv_gic_get_distributor_reg(GICD_CTLR)?
  darwin.hv_gic_set_distributor_reg(GICD_CTLR, ctlr)
  assert darwin.hv_gic_get_distributor_reg(GICD_CTLR)? == ctlr
  let router = darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)?
  let routed = router.word_xor(4294967296)
  darwin.hv_gic_set_distributor_reg(GICD_IROUTER32, routed)
  assert darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)? == routed
  darwin.hv_gic_set_distributor_reg(GICD_IROUTER32, router)
  assert darwin.hv_gic_get_distributor_reg(GICD_IROUTER32)? == router

  # Redistributor: ISENABLER0 accepts the virtual timer PPI 27 enable bit.
  let enabled = darwin.hv_gic_get_redistributor_reg(vcpu, GICR_ISENABLER0)?
  let with_timer = enabled.word_or(GICR_ISENABLER0_PPI27)
  darwin.hv_gic_set_redistributor_reg(vcpu, GICR_ISENABLER0, with_timer)
  assert darwin.hv_gic_get_redistributor_reg(vcpu, GICR_ISENABLER0)? == with_timer

  # ICC: PMR_EL1 accepts the architected maximum priority mask.
  let pmr = darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)?
  darwin.hv_gic_set_icc_reg(vcpu, ICC_PMR_EL1, ICC_PMR_MAX)
  assert darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)? == ICC_PMR_MAX
  darwin.hv_gic_set_icc_reg(vcpu, ICC_PMR_EL1, pmr)
  assert darwin.hv_gic_get_icc_reg(vcpu, ICC_PMR_EL1)? == pmr

  # Fail-closed validation before the framework is called.
  match darwin.hv_gic_get_distributor_reg(65536) {
    Err(.Invalid {..}) => {}
    Err(other) => { fail f"an out-of-range distributor register reported {other.message}" }
    Ok(_) => { fail "an out-of-range distributor register was accepted" }
  }
  match darwin.hv_gic_get_redistributor_reg(vcpu, 131072) {
    Err(.Invalid {..}) => {}
    Err(other) => { fail f"an out-of-range redistributor register reported {other.message}" }
    Ok(_) => { fail "an out-of-range redistributor register was accepted" }
  }
  match darwin.hv_gic_get_icc_reg(vcpu, 50779) {
    Err(.Invalid {..}) => {}
    Err(other) => { fail f"an unknown ICC register reported {other.message}" }
    Ok(_) => { fail "an unknown ICC register was accepted" }
  }
  print "gic-ok"
  Ok(())
}

main()
