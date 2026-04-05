/* Ring-3 Phase 3 servers: init + ping, shared int 0x80 ABI (see abi crate). */
.section .text.user, "ax"
.global user_phase3_init
.global user_phase3_ping

user_phase3_init:
    /* recv(port=0, scratch): rax=SYSCALL_RECV */
    movabs $user_ipc_scratch, %rsi
    mov $0, %edi
    mov $3, %eax
    int $0x80
    /* write('I') */
    mov $0, %eax
    mov $73, %edi
    int $0x80
    /* send(1, a=1, b=0) */
    mov $2, %eax
    mov $1, %edi
    mov $1, %esi
    xor %edx, %edx
    int $0x80
    /* yield_peer → run ping */
    mov $6, %eax
    int $0x80
    /* recv(0) — reply from ping */
    movabs $user_ipc_scratch, %rsi
    mov $0, %edi
    mov $3, %eax
    int $0x80
    /* exit */
    mov $4, %eax
    int $0x80
1:
    hlt
    jmp 1b

user_phase3_ping:
    movabs $(user_ipc_scratch + 4096), %rsi
    mov $1, %edi
    mov $3, %eax
    int $0x80
    mov $0, %eax
    mov $80, %edi
    int $0x80
    mov $2, %eax
    mov $0, %edi
    mov $2, %esi
    xor %edx, %edx
    int $0x80
    mov $6, %eax
    int $0x80
2:
    hlt
    jmp 2b
