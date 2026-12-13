# Virtual Machine (VM)

- **Definisi**: lingkungan komputer virtual yang meniru perangkat keras asli agar OS (*guest*) dapat berjalan terisolasi di atas sistem lain (*host*).
- **Cara Kerja**: hypervisor mencegat instruksi sensitif/I/O dari guest OS dan memetakannya ke resource host atau perangkat lunak emulasi.
- **Tipe Hypervisor**:
  - **Type 1 (Bare-Metal)**: berjalan langsung di atas hardware fisik (contoh: KVM, Xen, ESXi).
  - **Type 2 (Hosted)**: berjalan sebagai aplikasi di atas host OS (contoh: QEMU TCG, VirtualBox).
- **Contoh di `nazo-os`**:
  - `nazo-os` berperan sebagai **guest OS** yang diboot oleh firmware UEFI (OVMF) + bootloader Limine di atas QEMU (`scripts/run.sh`).
  - Semua hardware yang diakses kernel (PIT `0x40`, PIC `0x20`, PS/2 `0x60`, COM1 `0x3f8`, framebuffer, `isa-debug-exit` `0xf4`) adalah device virtual dari QEMU.
