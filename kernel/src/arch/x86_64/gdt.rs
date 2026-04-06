//! GDT + TSS (RSP0). Table lives in `static` so `lgdt` satisfies `&'static`.
use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use x86_64::instructions::segmentation::{Segment, CS, DS, ES, FS, GS, SS};
use x86_64::instructions::tables::load_tss;
use x86_64::structures::gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector};
use x86_64::structures::tss::TaskStateSegment;
use x86_64::VirtAddr;

pub const IST_DF_INDEX: u16 = 0;
pub const IST_TIMER_INDEX: u16 = 1;

#[allow(dead_code)]
struct Selectors {
    kernel_code: SegmentSelector,
    kernel_data: SegmentSelector,
    user_code: SegmentSelector,
    user_data: SegmentSelector,
    tss_selector: SegmentSelector,
}

static mut GDT_STORAGE: MaybeUninit<GlobalDescriptorTable<16>> = MaybeUninit::uninit();
static mut TSS_STORAGE: MaybeUninit<TaskStateSegment> = MaybeUninit::uninit();
static mut SEL: MaybeUninit<Selectors> = MaybeUninit::uninit();

pub fn init() {
    const STACK_SIZE: usize = 4096 * 5;
    static mut RSP0_STACK: [u8; STACK_SIZE] = [0; STACK_SIZE];
    static mut DF_IST_STACK: [u8; STACK_SIZE] = [0; STACK_SIZE];
    static mut TIMER_IST_STACK: [u8; STACK_SIZE] = [0; STACK_SIZE];

    unsafe {
        let mut tss = TaskStateSegment::new();
        let rsp0_top = VirtAddr::from_ptr(addr_of_mut!(RSP0_STACK)) + STACK_SIZE as u64;
        let df_ist_top = VirtAddr::from_ptr(addr_of_mut!(DF_IST_STACK)) + STACK_SIZE as u64;
        let timer_ist_top = VirtAddr::from_ptr(addr_of_mut!(TIMER_IST_STACK)) + STACK_SIZE as u64;

        tss.privilege_stack_table[0] = rsp0_top;
        tss.interrupt_stack_table[IST_DF_INDEX as usize] = df_ist_top;
        tss.interrupt_stack_table[IST_TIMER_INDEX as usize] = timer_ist_top;
        let tss_cell = addr_of_mut!(TSS_STORAGE);
        tss_cell.write(MaybeUninit::new(tss));
        let tss_ref = (*tss_cell).assume_init_mut();

        let mut gdt = GlobalDescriptorTable::<16>::empty();
        let kernel_code = gdt.append(Descriptor::kernel_code_segment());
        let kernel_data = gdt.append(Descriptor::kernel_data_segment());
        let user_code = gdt.append(Descriptor::user_code_segment());
        let user_data = gdt.append(Descriptor::user_data_segment());
        let tss_selector = gdt.append(Descriptor::tss_segment(&*tss_ref));

        let gdt_cell = addr_of_mut!(GDT_STORAGE);
        gdt_cell.write(MaybeUninit::new(gdt));
        (*gdt_cell).assume_init_ref().load();

        CS::set_reg(kernel_code);
        DS::set_reg(kernel_data);
        ES::set_reg(kernel_data);
        FS::set_reg(kernel_data);
        GS::set_reg(kernel_data);
        SS::set_reg(kernel_data);
        load_tss(tss_selector);

        let sel_cell = addr_of_mut!(SEL);
        sel_cell.write(MaybeUninit::new(Selectors {
            kernel_code,
            kernel_data,
            user_code,
            user_data,
            tss_selector,
        }));
    }
}

pub fn kernel_code_selector() -> SegmentSelector {
    unsafe { (*addr_of_mut!(SEL)).assume_init_ref().kernel_code }
}

pub fn kernel_data_selector() -> SegmentSelector {
    unsafe { (*addr_of_mut!(SEL)).assume_init_ref().kernel_data }
}

pub fn user_code_selector() -> SegmentSelector {
    unsafe { (*addr_of_mut!(SEL)).assume_init_ref().user_code }
}

pub fn user_data_selector() -> SegmentSelector {
    unsafe { (*addr_of_mut!(SEL)).assume_init_ref().user_data }
}
