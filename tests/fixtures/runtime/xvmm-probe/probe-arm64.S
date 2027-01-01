// The AArch64 probe guest: runs a list of operations and reports each result on
// a serial port, like guest/probe.c on x86. The image is a flat arm64 Linux
// Image: a 64-byte header (ARM\x64 magic at 0x38) then code, loaded at the
// board's kernel load address with the script block at image offset 0x8000
// (struct script, same layout as probe.c). The evaluator patches the operations
// into .script and the serial port into the script's reserved word at offset 24:
// low 32 bits its base address, bit 32 set for a PL011 and clear for an
// ns16550a (the board's serial, as Firecracker's arm64 board has it).
//
// Shutdown: PSCI SYSTEM_OFF through HVC. AArch64-specific operations start at
// code 64; see lib/arm.xsh.

        .text
        .balign 4096
        .global _start
_image:
        b       1f                      // code0: branch over the header
        .word   0                       // code1
        .quad   0                       // text_offset
        .quad   0                       // image_size: build fills the real size
        .quad   10                      // flags: little-endian (0), 4 KiB pages (1), placement anywhere (1)
        .quad   0, 0, 0                 // res2, res3, res4
        .word   0x644d5241              // magic "ARMd"
        .word   0                       // res5
1:
_start:
        adr     x19, script             // x19 = script block
        mov     sp, x19                 // stack grows down from the script
        ldr     x13, [x19, #24]         // serial: base in the low 32 bits, bit 32 PL011
        lsr     x14, x13, #32
        mov     w13, w13
        ldr     x18, [x19, #16]         // count
        add     x20, x19, #32           // op pointer
        add     x21, x20, x18, lsl #5   // end of the operations
        adr     x0, m_probe
        bl      puts
        b       loop

        .balign 16
        .ltorg

// ---------------------------------------------------------------- output

// putc: w0 = byte, to the serial port in x13; x14 selects PL011 (nonzero) or
// ns16550a (zero).
putc:
        cbnz    x14, 2f
1:      ldrb    w10, [x13, #5]          // 16550 line status: THRE (bit 5)
        tbz     w10, #5, 1b             // wait while the transmitter holds a byte
        strb    w0, [x13]
        ret
2:      ldr     w10, [x13, #0x18]       // PL011 flag register: TXFF (bit 5)
        tbnz    w10, #5, 2b
        str     w0, [x13]
        ret

// puts: x0 = NUL-terminated string
puts:
        stp     x29, x30, [sp, #-16]!
        mov     x29, sp
        mov     x7, x0
2:      ldrb    w0, [x7], #1
        cbz     w0, 3f
        bl      putc
        b       2b
3:      ldp     x29, x30, [sp], #16
        ret

// put_hex: x0 = value, w1 = digits
put_hex:
        stp     x29, x30, [sp, #-32]!
        mov     x29, sp
        str     x0, [sp, #16]
        mov     w6, w1
4:      subs    w6, w6, #1
        b.mi    5f
        lsl     w4, w6, #2
        ldr     x5, [sp, #16]
        lsr     x5, x5, x4
        and     w5, w5, #15
        adr     x11, hexdigits
        ldrb    w0, [x11, x5]
        bl      putc
        b       4b
5:      ldp     x29, x30, [sp], #32
        ret

// put_num: x0 = value, at least one hex digit
put_num:
        clz     x1, x0
        mov     w2, #64
        sub     w2, w2, w1
        add     w2, w2, #3
        lsr     w2, w2, #2
        mov     w3, #1
        cmp     w2, w3
        csel    w1, w2, w3, gt
        b       put_hex

// label: w0 = tag, prints "TAG="
label:
        stp     x29, x30, [sp, #-32]!
        mov     x29, sp
        str     x0, [sp, #16]
        bl      put_num
        mov     w0, #0x3d
        bl      putc
        ldr     x0, [sp, #16]
        ldp     x29, x30, [sp], #32
        ret

// value: x0 = tag, x1 = value, prints "TAG=VALUE\n"
value:
        stp     x29, x30, [sp, #-32]!
        mov     x29, sp
        stp     x0, x1, [sp, #16]
        bl      label
        ldr     x0, [sp, #24]
        bl      put_num
        mov     w0, #10
        bl      putc
        ldp     x29, x30, [sp], #32
        ret

// report: x0 = tag, x1 = string, prints "TAG=STRING\n"
report:
        stp     x29, x30, [sp, #-32]!
        mov     x29, sp
        stp     x0, x1, [sp, #16]
        bl      label
        ldr     x0, [sp, #24]
        bl      puts
        mov     w0, #10
        bl      putc
        ldp     x29, x30, [sp], #32
        ret

// newline
newline:
        mov     w0, #10
        b       putc

// ---------------------------------------------------------------- memory

// load: x0 = address, w1 = width in bytes -> x0. Misaligned addresses
// assemble the bytes, so a case never depends on host alignment policy.
load:
        cmp     w1, #1
        b.ne    1f
        ldrb    w0, [x0]
        ret
1:      cmp     w1, #2
        b.ne    2f
        tst     x0, #1
        b.eq    11f
        ldrb    w2, [x0]
        ldrb    w3, [x0, #1]
        orr     w0, w2, w3, lsl #8
        ret
11:     ldrh    w0, [x0]
        ret
2:      cmp     w1, #4
        b.ne    3f
        tst     x0, #3
        b.eq    21f
        ldrb    w2, [x0]
        ldrb    w3, [x0, #1]
        orr     w2, w2, w3, lsl #8
        ldrb    w3, [x0, #2]
        orr     w2, w2, w3, lsl #16
        ldrb    w3, [x0, #3]
        orr     w0, w2, w3, lsl #24
        ret
21:     ldr     w0, [x0]
        ret
3:      tst     x0, #7
        b.eq    31f
        ldrb    w1, [x0]
        ldrb    w2, [x0, #1]
        orr     w1, w1, w2, lsl #8
        ldrb    w2, [x0, #2]
        orr     x1, x1, x2, lsl #16
        ldrb    w2, [x0, #3]
        orr     x1, x1, x2, lsl #24
        ldrb    w2, [x0, #4]
        orr     x1, x1, x2, lsl #32
        ldrb    w2, [x0, #5]
        orr     x1, x1, x2, lsl #40
        ldrb    w2, [x0, #6]
        orr     x1, x1, x2, lsl #48
        ldrb    w2, [x0, #7]
        orr     x0, x1, x2, lsl #56
        ret
31:     ldr     x0, [x0]
        ret

// store: x0 = address, x1 = value, w2 = width. Misaligned addresses store
// byte by byte for the same reason.
store:
        cmp     w2, #1
        b.ne    1f
        strb    w1, [x0]
        ret
1:      cmp     w2, #2
        b.ne    2f
        tst     x0, #1
        b.eq    11f
        strb    w1, [x0]
        lsr     w3, w1, #8
        strb    w3, [x0, #1]
        ret
11:     strh    w1, [x0]
        ret
2:      cmp     w2, #4
        b.ne    3f
        tst     x0, #3
        b.eq    21f
        strb    w1, [x0]
        lsr     w3, w1, #8
        strb    w3, [x0, #1]
        lsr     w3, w1, #16
        strb    w3, [x0, #2]
        lsr     w3, w1, #24
        strb    w3, [x0, #3]
        ret
21:     str     w1, [x0]
        ret
3:      tst     x0, #7
        b.eq    31f
        strb    w1, [x0]
        lsr     x2, x1, #8
        strb    w2, [x0, #1]
        lsr     x2, x1, #16
        strb    w2, [x0, #2]
        lsr     x2, x1, #24
        strb    w2, [x0, #3]
        lsr     x2, x1, #32
        strb    w2, [x0, #4]
        lsr     x2, x1, #40
        strb    w2, [x0, #5]
        lsr     x2, x1, #48
        strb    w2, [x0, #6]
        lsr     x2, x1, #56
        strb    w2, [x0, #7]
        ret
31:     str     x1, [x0]
        ret

// sum: x0 = address, x1 = length -> x0 FNV-1a 64-bit hash of the bytes
sum:
        // FNV-1a 64-bit: seed 0xcbf29ce484222325, multiplier 0x100000001b3
        movz    x2, #0x2325
        movk    x2, #0x8422, lsl #16
        movk    x2, #0x9ce4, lsl #32
        movk    x2, #0xcbf2, lsl #48
        mov     x3, x0
        add     x4, x0, x1
        movz    x6, #0x01b3
        movz    x7, #0x0001, lsl #48
        lsr     x7, x7, #8
        orr     x6, x6, x7
1:      cmp     x3, x4
        b.hs    2f
        ldrb    w5, [x3], #1
        eor     x2, x2, x5
        mul     x2, x2, x6
        b       1b
2:      mov     x0, x2
        ret

// pattern: x0 = seed, x1 = address -> x0 (same formula as probe.c)
pattern:
        // (address ^ seed) * 0x9e3779b97f4a7c15, then v ^ (v >> 29)
        eor     x2, x0, x1
        movz    x3, #0x7c15
        movk    x3, #0x9e37, lsl #16
        movk    x3, #0x79b9, lsl #32
        movk    x3, #0x9e37, lsl #48
        mul     x2, x2, x3
        lsr     x3, x2, #29
        eor     x0, x2, x3
        ret

// ---------------------------------------------------------------- main loop

loop:
        cmp     x20, x21
        b.hs    done
        ldrh    w0, [x20]               // code
        ldrh    w23, [x20, #2]          // width
        ldr     w22, [x20, #4]          // tag
        ldr     x24, [x20, #8]          // a
        ldr     x25, [x20, #16]         // b
        ldr     x26, [x20, #24]         // c
        add     x20, x20, #32           // next op

        cmp     w0, #1
        b.eq    op_print
        cmp     w0, #2
        b.eq    op_read
        cmp     w0, #3
        b.eq    op_write
        cmp     w0, #6
        b.eq    op_dump
        cmp     w0, #7
        b.eq    op_copy
        cmp     w0, #8
        b.eq    op_fill
        cmp     w0, #16
        b.eq    op_sleep
        cmp     w0, #19
        b.eq    op_halt
        cmp     w0, #21
        b.eq    op_sum
        cmp     w0, #22
        b.eq    op_check_zero
        cmp     w0, #26
        b.eq    op_info
        cmp     w0, #27
        b.eq    op_repeat
        cmp     w0, #29
        b.eq    op_order
        cmp     w0, #30
        b.eq    op_match
        cmp     w0, #31
        b.eq    op_add
        cmp     w0, #32
        b.eq    op_processor
        cmp     w0, #33
        b.eq    op_pattern
        cmp     w0, #34
        b.eq    op_check_pattern
        cmp     w0, #64
        b.eq    op_psci
        cmp     w0, #65
        b.eq    op_sysread
        cmp     w0, #66
        b.eq    op_syswrite
        cmp     w0, #67
        b.eq    op_uart_read
        cmp     w0, #68
        b.eq    op_counter
        mov     x1, x22
        // unknown
        adr     x2, m_unknown
        b       op_report

op_print:
        movz    x4, #0x0001, lsl #16
        add     x0, x19, x4
        add     x0, x0, #32
        add     x0, x0, x24
        mov     x1, x25
        bl      putn
        bl      newline
        b       loop

op_read:
        mov     x0, x24
        mov     w1, w23
        bl      load
        mov     x27, x0
        mov     x0, x22
        bl      label
        mov     x0, x27
        add     w1, w23, w23            // 2 * width digits, as probe.c
        bl      put_hex
        bl      newline
        b       loop

op_write:
        mov     x0, x24
        mov     x1, x25
        mov     w2, w23
        bl      store
        b       loop

op_dump:
        mov     x0, x22
        bl      label
        mov     x27, x24
        mov     x28, x25
1:      cbz     x28, 2f
        ldrb    w0, [x27], #1
        mov     w1, #2
        bl      put_hex
        sub     x28, x28, #1
        b       1b
2:      bl      newline
        b       loop

op_copy:
        movz    x4, #0x0001, lsl #16
        add     x27, x19, x4
        add     x27, x27, #32
        add     x27, x27, x25
        mov     x28, x26
1:      cbz     x28, 2f
        ldrb    w0, [x27], #1
        strb    w0, [x24], #1
        sub     x28, x28, #1
        b       1b
2:      b       loop

op_fill:
        mov     x27, x24
        mov     x28, x25
1:      cbz     x28, 2f
        strb    w26, [x27], #1
        sub     x28, x28, #1
        b       1b
2:      b       loop

op_sleep:
        // wait a milliseconds on the virtual counter
        mrs     x27, cntfrq_el0
        mov     x28, x24
        mul     x27, x27, x28
        movz    x28, #1000
        udiv    x27, x27, x28          // ticks to wait
        mrs     x28, cntvct_el0
        add     x27, x27, x28          // end
1:      mrs     x28, cntvct_el0
        cmp     x28, x27
        b.lo    1b
        b       loop

op_halt:
        wfi
        b       op_halt

op_sum:
        mov     x0, x24
        mov     x1, x25
        bl      sum
        mov     x1, x0
        mov     x0, x22
        bl      value
        b       loop

op_check_zero:
        mov     x27, x24
        mov     x28, x25              // length
        mov     x7, #8
        // scan in 8-byte steps while a full word fits and is zero
        mov     x6, #0
1:      sub     x5, x25, x6
        cmp     x5, #8
        b.lo    3f
        add     x4, x24, x6
        ldr     x4, [x4]
        cbnz    x4, 4f
        add     x6, x6, #8
        b       1b
3:      // tail bytes
        cmp     x6, x25
        b.hs    5f
        add     x4, x24, x6
        ldrb    w4, [x4]
        cbnz    w4, 4f
        add     x6, x6, #1
        b       3b
4:      mov     x0, x22
        adr     x1, m_nonzero
        bl      report
        b       loop
5:      mov     x0, x22
        adr     x1, m_ok
        bl      report
        b       loop

op_info:
        mov     x0, x22
        adr     x1, m_arm64
        bl      report
        b       loop

op_repeat:
        movz    x4, #0x0001, lsl #16
        add     x27, x19, x4
        add     x27, x27, #32
        add     x27, x27, x26
        ldrb    w28, [x27]
        cmp     x28, x25
        b.hs    1f
        add     w28, w28, #1
        strb    w28, [x27]
        // jump back to op index a
        add     x20, x19, #32
        add     x20, x20, x24, lsl #5
        b       loop
1:      strb    wzr, [x27]
        b       loop

op_order:
        ldr     x27, [x24]
        ldr     x28, [x25]
        cmp     x27, x28
        b.hi    1f
        mov     x0, x22
        adr     x1, m_ok
        bl      report
        b       loop
1:      mov     x0, x22
        adr     x1, m_bad
        bl      report
        b       loop

op_match:
        movz    x4, #0x0001, lsl #16
        add     x27, x19, x4
        add     x27, x27, #32
        add     x27, x27, x25         // blob + b
        mov     x28, #0               // i
1:      cmp     x28, x26
        b.hs    2f
        add     x4, x24, x28
        ldrb    w4, [x4]
        add     x5, x27, x28
        ldrb    w5, [x5]
        cmp     w4, w5
        b.ne    3f
        add     x28, x28, #1
        b       1b
2:      mov     x0, x22
        adr     x1, m_ok
        bl      report
        b       loop
3:      mov     x0, x22
        adr     x1, m_differs
        bl      report
        b       loop

op_add:
        ldr     x27, [x24]
        add     x27, x27, x25
        str     x27, [x24]
        b       loop

op_processor:
        mrs     x1, mpidr_el1
        mov     x0, x22
        bl      value
        b       loop

op_pattern:
        mov     x27, x24
        mov     x28, #0
1:      cmp     x28, x25
        b.hs    2f
        add     x4, x24, x28
        mov     x0, x26
        mov     x1, x4
        bl      pattern
        add     x4, x24, x28
        str     x0, [x4]
        add     x28, x28, #8
        b       1b
2:      b       loop

op_check_pattern:
        mov     x28, #0
1:      cmp     x28, x25
        b.hs    2f
        add     x4, x24, x28
        mov     x0, x26
        mov     x1, x4
        bl      pattern
        add     x4, x24, x28
        ldr     x5, [x4]
        cmp     x5, x0
        b.ne    3f
        add     x28, x28, #8
        b       1b
2:      mov     x0, x22
        adr     x1, m_ok
        bl      report
        b       loop
3:      mov     x0, x22
        adr     x1, m_wrong
        bl      report
        b       loop

// PSCI call: x0 = a, x1 = b, x2 = c, x3 = 0 -> returns x0
op_psci:
        mov     x0, x24
        mov     x1, x25
        mov     x2, x26
        mov     x3, #0
        hvc     #0
        mov     x1, x0
        mov     x0, x22
        bl      value
        b       loop

// SYSREAD: index a -> value(tag, v)
op_sysread:
        mov     x27, x24
        cmp     x27, #0
        b.ne    1f
        mrs     x1, mpidr_el1
        b       op_sysread_done
1:      cmp     x27, #1
        b.ne    2f
        mrs     x1, midr_el1
        b       op_sysread_done
2:      cmp     x27, #2
        b.ne    3f
        mrs     x1, cntfrq_el0
        b       op_sysread_done
3:      cmp     x27, #3
        b.ne    4f
        mrs     x1, cntvct_el0
        b       op_sysread_done
4:      cmp     x27, #4
        b.ne    5f
        mrs     x1, tpidr_el1
        b       op_sysread_done
5:      cmp     x27, #5
        b.ne    6f
        mrs     x1, currentel
        lsr     x1, x1, #2
        b       op_sysread_done
6:      cmp     x27, #6
        b.ne    7f
        mrs     x1, daif
        b       op_sysread_done
7:      cmp     x27, #7
        b.ne    8f
        mrs     x1, sctlr_el1
        b       op_sysread_done
8:      cmp     x27, #8
        b.ne    9f
        mrs     x1, cntv_ctl_el0
        b       op_sysread_done
9:      cmp     x27, #9
        b.ne    10f
        mrs     x1, cntv_cval_el0
        b       op_sysread_done
10:     mov     x1, #0xffffffffffffffff
op_sysread_done:
        mov     x0, x22
        bl      value
        b       loop

// SYSWRITE: index a, value b
op_syswrite:
        mov     x27, x24
        mov     x28, x25
        cmp     x27, #4
        b.ne    1f
        msr     tpidr_el1, x28
        b       loop
1:      cmp     x27, #8
        b.ne    2f
        msr     cntv_ctl_el0, x28
        b       loop
2:      cmp     x27, #9
        b.ne    3f
        msr     cntv_cval_el0, x28
        b       loop
3:      b       loop

// UART read: wait a ms for one byte from the serial port in x13
op_uart_read:
        mrs     x28, cntfrq_el0
        mul     x28, x28, x24
        movz    x4, #1000
        udiv    x28, x28, x4
        mrs     x4, cntvct_el0
        add     x28, x28, x4
        cbnz    x14, 12f
1:      ldrb    w4, [x13, #5]           // 16550 line status: DR (bit 0)
        tbnz    w4, #0, 2f
        mrs     x4, cntvct_el0
        cmp     x4, x28
        b.lo    1b
        mov     x0, x22
        adr     x1, m_timeout
        bl      report
        b       loop
2:      ldrb    w1, [x13]
        mov     x0, x22
        bl      value
        b       loop
12:     ldr     w4, [x13, #0x18]
        tbnz    w4, #4, 13f             // PL011: RXFE clear
        mrs     x4, cntvct_el0
        cmp     x4, x28
        b.lo    12b
        mov     x0, x22
        adr     x1, m_timeout
        bl      report
        b       loop
13:     ldr     w1, [x13]
        mov     x0, x22
        bl      value
        b       loop

// COUNTER: store CNTVCT_EL0 at a
op_counter:
        mrs     x27, cntvct_el0
        str     x27, [x24]
        b       loop

op_report:
        mov     x0, x1
        mov     x1, x2
        bl      report
        b       loop

done:
        adr     x0, m_end
        bl      puts
        movz    x0, #0x0008
        movk    x0, #0x8400, lsl #16
        hvc     #0
1:      wfi
        b       1b

// putn: x0 = address, x1 = count
putn:
        stp     x29, x30, [sp, #-32]!
        mov     x29, sp
        stp     x0, x1, [sp, #16]
1:      ldr     x1, [sp, #24]
        cbz     x1, 2f
        ldr     x2, [sp, #16]
        ldrb    w0, [x2], #1
        str     x2, [sp, #16]
        bl      putc
        sub     x1, x1, #1
        str     x1, [sp, #24]
        b       1b
2:      ldp     x29, x30, [sp], #32
        ret

// ---------------------------------------------------------------- data

        .balign 8
hexdigits:
        .ascii  "0123456789abcdef"
m_probe:        .asciz "probe\n"
m_end:          .asciz "end"
m_ok:           .asciz "ok"
m_bad:          .asciz "bad"
m_unknown:      .asciz "unknown"
m_differs:      .asciz "differs"
m_wrong:        .asciz "wrong"
m_nonzero:      .asciz "nonzero"
m_timeout:      .asciz "timeout"
m_arm64:        .asciz "protocol arm64"

        .balign 4096
        .org    0x8000
script:
        .ascii  "XVMM-PROBE-ARM64"
        .quad   0                       // count
        .quad   0                       // reserved
        .space  2048 * 32               // operations
        .space  131072                  // blob
