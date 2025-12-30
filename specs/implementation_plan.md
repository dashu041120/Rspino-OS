# RspinoOS 实现计划

> 基于 StarryOS 和 starry-mix 的宏内核实现规划

---

## 项目概述

**目标**: 实现一个通过 oscomp 测试用例的 RISC-V 64 宏内核

**设计文档**:
- [00-overview.md](./00-overview.md) - 总体架构
- [01-syscalls.md](./01-syscalls.md) - 系统调用设计
- [02-memory.md](./02-memory.md) - 内存管理
- [03-process.md](./03-process.md) - 进程管理
- [04-filesystem.md](./04-filesystem.md) - 文件系统
- [05-hal.md](./05-hal.md) - 硬件抽象层
- [06-signal.md](./06-signal.md) - 信号机制
- [07-errno.md](./07-errno.md) - 错误码定义

---

## 实现阶段

### Phase 1: 项目搭建 (Week 1)

#### 1.1 基础框架
- [ ] 创建 Cargo 项目结构
- [ ] 配置 riscv64gc-unknown-none-elf 目标
- [ ] 编写链接脚本
- [ ] 实现启动代码 (entry.S)
- [ ] 集成 ArceOS 的 axhal 模块

#### 1.2 基础设施
- [ ] 实现 panic handler
- [ ] 实现日志系统 (基于 log crate)
- [ ] 实现控制台输出 (SBI)
- [ ] 配置 QEMU 运行脚本

#### 1.3 中断处理
- [ ] 实现 trap 入口 (汇编)
- [ ] 实现 trap 分发
- [ ] 实现时钟中断处理

### Phase 2: 内存管理 (Week 2)

#### 2.1 物理内存
- [ ] 解析内存布局
- [ ] 实现栈式页帧分配器
- [ ] 测试分配/回收

#### 2.2 虚拟内存
- [ ] 实现 Sv39 页表操作
- [ ] 实现内核地址空间
- [ ] 实现用户地址空间

#### 2.3 Syscall
- [ ] sys_brk
- [ ] sys_mmap
- [ ] sys_munmap

### Phase 3: 进程管理 (Week 3)

#### 3.1 进程控制块
- [ ] 定义 PCB 数据结构
- [ ] 实现内核栈分配
- [ ] 实现用户上下文

#### 3.2 调度器
- [ ] 实现进程队列
- [ ] 实现轮转调度
- [ ] 实现上下文切换

#### 3.3 Syscall
- [ ] sys_clone (fork)
- [ ] sys_execve
- [ ] sys_exit
- [ ] sys_wait4
- [ ] sys_getpid / sys_getppid
- [ ] sys_sched_yield

### Phase 4: 文件系统 (Week 4)

#### 4.1 VFS 框架
- [ ] 定义 File/Directory trait
- [ ] 实现文件描述符表
- [ ] 实现标准 IO

#### 4.2 FAT32
- [ ] 集成 VirtIO 块设备
- [ ] 集成 rust-fatfs
- [ ] 实现挂载点管理

#### 4.3 Syscall
- [ ] sys_openat / sys_close
- [ ] sys_read / sys_write
- [ ] sys_getcwd / sys_chdir
- [ ] sys_fstat / sys_getdents64
- [ ] sys_dup / sys_dup3
- [ ] sys_pipe2

### Phase 5: 信号与完善 (Week 5)

#### 5.1 信号框架
- [ ] 实现 SigSet 和 SignalHandler 结构
- [ ] 实现信号发送 (send_signal)
- [ ] 实现信号处理 (handle_pending_signals)
- [ ] sys_rt_sigaction / sys_rt_sigprocmask
- [ ] sys_kill
- [ ] signal trampoline 和 sigreturn

#### 5.2 剩余 Syscall
- [ ] sys_mkdirat / sys_unlinkat / sys_linkat
- [ ] sys_mount / sys_umount2
- [ ] sys_uname
- [ ] sys_times / sys_gettimeofday / sys_nanosleep

#### 5.3 错误处理
- [ ] 实现完整 errno 映射 (参考 07-errno.md)
- [ ] 完善用户内存访问检查
- [ ] 添加边界条件处理

#### 5.4 测试
- [ ] 运行 oscomp 测试用例
- [ ] 调试失败用例
- [ ] 性能基准测试

---

## 验证计划

### 编译验证

```bash
# 编译内核
make build ARCH=riscv64

# 期望结果: 生成 rspinos.bin
```

### 单元测试

由于是裸机内核，单元测试在 QEMU 中运行：

```bash
# 运行内核自检
make test-kernel

# 期望: 输出 "All kernel tests passed!"
```

### 集成测试 (oscomp 测试用例)

```bash
# 1. 准备测试用例文件系统
make prepare-testcases

# 2. 运行测试
make test-oscomp

# 期望: 大部分测试用例 PASS
# 输出类似:
#   [PASS] getpid
#   [PASS] fork
#   [PASS] execve
#   ...
```

### 手动验证

1. **启动验证**:
   ```bash
   make run
   # 期望: 看到内核启动日志，进入 shell 或运行 init
   ```

2. **基本 syscall 验证**:
   - 编写简单的用户程序测试 getpid, write 等
   - 确认返回值正确

3. **进程管理验证**:
   - fork + wait 测试
   - execve 加载新程序测试

---

## 依赖库

### 核心依赖 (需要 fork/适配)
- **axhal**: ArceOS 硬件抽象层
- **axlog**: 日志系统
- **rust-fatfs**: FAT32 文件系统

### 标准库替代
- **alloc**: Rust 核心分配库
- **spin**: 自旋锁
- **lazy_static**: 延迟初始化

### 工具库
- **bitflags**: 标志位操作
- **log**: 日志接口

---

## 与参考实现的差异

| 功能 | StarryOS/starry-mix | RspinoOS |
|------|---------------------|----------|
| 架构支持 | 多架构 | 仅 RISC-V 64 |
| 异步机制 | 同步+异步混合 | 仅同步 |
| 进程模型 | Session/ProcessGroup | 简化父子关系 |
| 信号 | 完整实现 | 基础框架 (发送/处理/handler) |
| 错误码 | 完整 | 完整 Linux 兼容 |
| 网络 | 支持 | 不支持 |
| 用户访存 | Exception Fixup | 传统地址校验 |

---

## 风险管理

| 风险 | 可能性 | 影响 | 缓解措施 |
|------|--------|------|----------|
| HAL 适配困难 | 中 | 高 | 最大复用 ArceOS |
| ELF 加载问题 | 中 | 中 | 使用成熟的 elf 解析库 |
| FAT32 兼容性 | 低 | 高 | 使用经过验证的实现 |
| 测试用例理解偏差 | 中 | 中 | 参考 Linux 和 StarryOS |

---

## 下一步行动

1. **创建项目骨架**
   - 初始化 Cargo 项目
   - 配置目标和编译选项

2. **集成 ArceOS HAL**
   - 添加 git submodule
   - 配置依赖

3. **实现最小启动**
   - 能够在 QEMU 中启动并打印 "Hello, RspinoOS!"

**请确认此计划是否符合您的期望，或提出修改建议。**
