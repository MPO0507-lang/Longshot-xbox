/* (longshot) HOS_NATIVE_SYNC_FAST's side of nn_os_sync.c's functions (nn_os_sync_native.h says what and why): each
   NAT(sym) is the HLE(sym) of that name over game/crates/hos-sync's objects. Included at the end of nn_os_sync.c, whose
   multi-wait, kinds and guest-word rules it uses. The virtual cores' checkpoint is made here, before the call, as obj()
   makes it: a wait in the Rust gives the core up and takes it back itself. */
#if NATIVE_SYNC_BUILT
#undef hos_guest_mutex_lock
#undef hos_guest_mutex_unlock
#undef hos_event_signal
#undef hos_event_init
#undef hos_system_event_init
#undef hos_system_event_signal
#undef hos_system_event_clear

#define NAT_CHECKPOINT() hos_vcore_checkpoint()   /* (virtual cores: every nn::os call, where a better waiter takes the core) */
static inline uint64_t nat_self(void) { return (uint64_t)(uintptr_t)hos_self(); }

/* ---- mutex: its number in the guest's own MutexType, as obj_by_word keeps it, in HOS_MUTEX_GUEST_ID's mode, which
   goes to the Rust's lookup with the word: 1 the lookup cache before the word, 2 the word first; 0, the guest struct is
   left alone. The word only where obj_by_word would touch it: in the guest window, on a 4-byte boundary, above the null
   pointer's pages; the Rust reads and writes it as an atomic, and says so at once when it wrote (hos_sync_native_wrote) */
static uint32_t *nat_mutex_word(uint64_t key, int mode) {
    if (!mode || key < MUTEX_GUEST_LOW || ((key + MUTEX_GUEST_WORD) & 3)) return NULL;
    char *m = (char *)hos_guest_range(key, MUTEX_GUEST_WORD + 4);
    return m ? (uint32_t *)(m + MUTEX_GUEST_WORD) : NULL;
}
static int nat_mutex_lock(uint64_t key, uint64_t lr) {   /* 1: the first attempt found it owned by another thread */
    NAT_CHECKPOINT();
    const int mode = mutex_guest_id();
    return hos_sync_mutex_lock(key, nat_mutex_word(key, mode), mode, nat_self(), lr);
}
static void nat_mutex_unlock(uint64_t key) {
    NAT_CHECKPOINT();
    const int mode = mutex_guest_id();
    hos_sync_mutex_unlock(key, nat_mutex_word(key, mode), mode, nat_self());
}
/* (the Rust's lookup, right after its store of a mutex's number in the guest word and before it tries for the mutex:
   the page marked as obj_by_word marks it, the write then the mark, so a capture taken while the lock sleeps behind
   the mutex's owner has the change) */
void hos_sync_native_wrote(uint32_t *word) { HOS_WRITTEN(word, 4); }
/* (the Rust's mutex_lock, with the mutex's lock held: the holder cannot unlock, end and be freed while it is named) */
void hos_sync_native_stuck(uint64_t key, uint64_t owner, uint32_t waiters) {
    char holder[48] = "nobody", waiter[48];
    if (owner) hos_thread_name_copy((HosThread *)(uintptr_t)owner, holder, sizeof holder);
    hos_thread_name_copy(hos_self(), waiter, sizeof waiter);
    hos_log("mutex %#llx: %s waiting 10 s; held by %s (%u waiting)", (unsigned long long)key, waiter, holder, (unsigned)waiters);
}

/* ---- events and semaphores: a change pokes WaitAny as event_signal and sema_release do (poke_multiwait reads the
   changed object's address alone) */
static void nat_poke(uint64_t key) {
    if (!__atomic_load_n(&mw_waiting, __ATOMIC_SEQ_CST)) return;
    Obj changed;
    changed.key = key;
    poke_multiwait(&changed);
}
static void nat_event_init(uint64_t key, int signaled, int clear_mode) {
    NAT_CHECKPOINT();
    hos_sync_event_init(key, signaled != 0, clear_mode == 1);
}
static void nat_event_signal(uint64_t key) {
    NAT_CHECKPOINT();
    if (hos_sync_event_signal(key)) nat_poke(key);
}
static void nat_event_clear(uint64_t key) {
    NAT_CHECKPOINT();
    hos_sync_event_clear(key);
}
static int nat_event_wait(uint64_t key, int64_t timeout_ns, int try_only) {
    NAT_CHECKPOINT();
    return hos_sync_event_wait(key, timeout_ns, try_only);
}
static void nat_sema_init(uint64_t key, int initial, int max) {
    NAT_CHECKPOINT();
    hos_sync_sema_init(key, initial, max);
}
static void nat_sema_release(uint64_t key, int n) {
    NAT_CHECKPOINT();
    hos_sync_sema_release(key, n);
    nat_poke(key);
}
static int nat_sema_acquire_for(uint64_t key, int64_t ns) {
    NAT_CHECKPOINT();
    return hos_sync_sema_acquire_for(key, ns);
}

/* (WaitAny, TimedWaitAny and TryWaitAny are not routed: nn_os_sync.c's wait_any is the one loop for both ways, and its
   holder_ready reads a watched event or semaphore from the Rust when the switch is on) */

/* ---- the functions, in nn_os_sync.c's order ---------------------------------------------------------------- */
NAT(_ZN2nn2os15InitializeMutexEPNS0_9MutexTypeEbi) { NAT_CHECKPOINT(); hos_sync_init(ARG(0), K_MUTEX); }
NAT(_ZN2nn2os13FinalizeMutexEPNS0_9MutexTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os9LockMutexEPNS0_9MutexTypeE) { nat_mutex_lock(ARG(0), c->x[30]); }
NAT(_ZN2nn2os11UnlockMutexEPNS0_9MutexTypeE) { nat_mutex_unlock(ARG(0)); }
NAT(_ZN2nn2os12TryLockMutexEPNS0_9MutexTypeE) { NAT_CHECKPOINT(); RET(hos_sync_mutex_try_lock(ARG(0), nat_self())); }
NAT(_ZN2nn2os28IsMutexLockedByCurrentThreadEPKNS0_9MutexTypeE) { NAT_CHECKPOINT(); RET(hos_sync_mutex_held(ARG(0), nat_self())); }
NAT(_ZN2nn2os27InitializeConditionVariableEPNS0_21ConditionVariableTypeE) { NAT_CHECKPOINT(); hos_sync_init(ARG(0), K_COND); }
NAT(_ZN2nn2os25FinalizeConditionVariableEPNS0_21ConditionVariableTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os23SignalConditionVariableEPNS0_21ConditionVariableTypeE) { NAT_CHECKPOINT(); hos_sync_cv_signal(ARG(0)); }
NAT(_ZN2nn2os26BroadcastConditionVariableEPNS0_21ConditionVariableTypeE) { NAT_CHECKPOINT(); hos_sync_cv_broadcast(ARG(0)); }
NAT(_ZN2nn2os21WaitConditionVariableEPNS0_21ConditionVariableTypeEPNS0_9MutexTypeE) { NAT_CHECKPOINT(); hos_sync_cv_wait(ARG(0), ARG(1), nat_self(), -1); }
NAT(_ZN2nn2os15InitializeEventEPNS0_9EventTypeEbNS0_14EventClearModeE) { nat_event_init(ARG(0), (int)(ARG(1) & 1), (int)ARG(2)); }
NAT(_ZN2nn2os13FinalizeEventEPNS0_9EventTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os11SignalEventEPNS0_9EventTypeE) { nat_event_signal(ARG(0)); }
NAT(_ZN2nn2os10ClearEventEPNS0_9EventTypeE) { nat_event_clear(ARG(0)); }
NAT(_ZN2nn2os20InitializeLightEventEPNS0_14LightEventTypeEbNS0_14EventClearModeE) { nat_event_init(ARG(0), (int)(ARG(1) & 1), (int)ARG(2)); }
NAT(_ZN2nn2os18FinalizeLightEventEPNS0_14LightEventTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os16SignalLightEventEPNS0_14LightEventTypeE) { nat_event_signal(ARG(0)); }
NAT(_ZN2nn2os15ClearLightEventEPNS0_14LightEventTypeE) { nat_event_clear(ARG(0)); }
NAT(_ZN2nn2os14WaitLightEventEPNS0_14LightEventTypeE) { nat_event_wait(ARG(0), 0, 0); }
NAT(_ZN2nn2os19TimedWaitLightEventEPNS0_14LightEventTypeENS_8TimeSpanE) { RET(nat_event_wait(ARG(0), (int64_t)ARG(1) > 0 ? (int64_t)ARG(1) : 1, (int64_t)ARG(1) <= 0)); }
NAT(_ZN2nn2os18DestroySystemEventEPNS0_15SystemEventTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os16ClearSystemEventEPNS0_15SystemEventTypeE) { nat_event_clear(ARG(0)); }
NAT(_ZN2nn2os15WaitSystemEventEPNS0_15SystemEventTypeE) { nat_event_wait(ARG(0), 0, 0); }
NAT(_ZN2nn2os18TryWaitSystemEventEPNS0_15SystemEventTypeE) { RET(nat_event_wait(ARG(0), 0, 1)); }
NAT(_ZN2nn2os19InitializeSemaphoreEPNS0_13SemaphoreTypeEii) { nat_sema_init(ARG(0), (int)ARG(1), (int)ARG(2)); }
NAT(_ZN2nn2os17FinalizeSemaphoreEPNS0_13SemaphoreTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os16AcquireSemaphoreEPNS0_13SemaphoreTypeE) { NAT_CHECKPOINT(); hos_sync_sema_acquire(ARG(0)); }
NAT(_ZN2nn2os16ReleaseSemaphoreEPNS0_13SemaphoreTypeEi) { nat_sema_release(ARG(0), (int)ARG(1)); }
NAT(_ZN2nn2os24InitializeLightSemaphoreEPNS0_18LightSemaphoreTypeEii) { nat_sema_init(ARG(0), (int)ARG(1), (int)ARG(2)); }
NAT(_ZN2nn2os22FinalizeLightSemaphoreEPNS0_18LightSemaphoreTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os21AcquireLightSemaphoreEPNS0_18LightSemaphoreTypeE) { NAT_CHECKPOINT(); hos_sync_sema_acquire(ARG(0)); }
NAT(_ZN2nn2os21ReleaseLightSemaphoreEPNS0_18LightSemaphoreTypeE) { nat_sema_release(ARG(0), 1); }
NAT(_ZN2nn2os21ReleaseLightSemaphoreEPNS0_18LightSemaphoreTypeEi) { nat_sema_release(ARG(0), (int)ARG(1)); }
NAT(_ZN2nn2os21TimedAcquireSemaphoreEPNS0_13SemaphoreTypeENS_8TimeSpanE) { RET(nat_sema_acquire_for(ARG(0), (int64_t)ARG(1))); }
NAT(_ZN2nn2os26TimedAcquireLightSemaphoreEPNS0_18LightSemaphoreTypeENS_8TimeSpanE) { RET(nat_sema_acquire_for(ARG(0), (int64_t)ARG(1))); }
NAT(_ZN2nn2os24TryAcquireLightSemaphoreEPNS0_18LightSemaphoreTypeE) { RET(nat_sema_acquire_for(ARG(0), 0)); }
NAT(_ZN2nn2os26InitializeReaderWriterLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); hos_sync_init(ARG(0), K_RWLOCK); }
NAT(_ZN2nn2os24FinalizeReaderWriterLockEPNS0_20ReaderWriterLockTypeE) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os15AcquireReadLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); hos_sync_rw_read(ARG(0), nat_self(), 0); }
NAT(_ZN2nn2os18TryAcquireReadLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); RET(hos_sync_rw_read(ARG(0), nat_self(), 1)); }
NAT(_ZN2nn2os15ReleaseReadLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); hos_sync_rw_unread(ARG(0)); }
NAT(_ZN2nn2os16AcquireWriteLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); hos_sync_rw_write(ARG(0), nat_self(), 0); }
NAT(_ZN2nn2os19TryAcquireWriteLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); RET(hos_sync_rw_write(ARG(0), nat_self(), 1)); }
NAT(_ZN2nn2os16ReleaseWriteLockEPNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); hos_sync_rw_unwrite(ARG(0), nat_self()); }
NAT(_ZN2nn2os30IsWriteLockHeldByCurrentThreadEPKNS0_20ReaderWriterLockTypeE) { NAT_CHECKPOINT(); RET(hos_sync_rw_write_held(ARG(0), nat_self())); }
NAT(_ZN2nn2os17CreateSystemEventEPNS0_15SystemEventTypeENS0_14EventClearModeEb) { nat_event_init(ARG(0), 0, (int)ARG(1)); RET(0); }
NAT(_ZN2nn2os17SignalSystemEventEPNS0_15SystemEventTypeE) { nat_event_signal(ARG(0)); }
NAT(_ZN2nn2os20TimedWaitSystemEventEPNS0_15SystemEventTypeENS_8TimeSpanE) { RET(nat_event_wait(ARG(0), (int64_t)ARG(1) > 0 ? (int64_t)ARG(1) : 1, (int64_t)ARG(1) <= 0)); }
NAT(_ZN2nn2os33AttachReadableHandleToSystemEventEPNS0_15SystemEventTypeEjbNS0_14EventClearModeE) { nat_event_init(ARG(0), 0, (int)ARG(3)); }
NAT(_ZN2nn2os33AttachWritableHandleToSystemEventEPNS0_15SystemEventTypeEjbNS0_14EventClearModeE) { nat_event_init(ARG(0), 0, (int)ARG(3)); }
NAT(_ZN2nn2os17AttachSystemEventEPNS0_15SystemEventTypeEjbjbNS0_14EventClearModeE) { nat_event_init(ARG(0), 0, (int)ARG(5)); }
NAT(_ZN2nn2os11SystemEventC2ENS0_14EventClearModeEb) { nat_event_init(ARG(0), 0, (int)ARG(1)); }
NAT(_ZN2nn2os11SystemEventD2Ev) { hos_sync_drop(ARG(0)); }
NAT(_ZN2nn2os9WaitEventEPNS0_9EventTypeE) { nat_event_wait(ARG(0), 0, 0); }
NAT(_ZN2nn2os12TryWaitEventEPNS0_9EventTypeE) { RET(nat_event_wait(ARG(0), 0, 1)); }
NAT(_ZN2nn2os14TimedWaitEventEPNS0_9EventTypeENS_8TimeSpanE) { RET(nat_event_wait(ARG(0), (int64_t)ARG(1) > 0 ? (int64_t)ARG(1) : 1, (int64_t)ARG(1) <= 0)); }
NAT(_ZN2nn2os17TryWaitLightEventEPNS0_14LightEventTypeE) { RET(nat_event_wait(ARG(0), 0, 1)); }
NAT(_ZN2nn2os26TimedWaitConditionVariableEPNS0_21ConditionVariableTypeEPNS0_9MutexTypeENS_8TimeSpanE) { NAT_CHECKPOINT(); RET(hos_sync_cv_wait(ARG(0), ARG(1), nat_self(), (int64_t)ARG(2) > 0 ? (int64_t)ARG(2) : 0)); }
NAT(_ZN2nn2os16ReleaseSemaphoreEPNS0_13SemaphoreTypeE) { nat_sema_release(ARG(0), 1); }
NAT(_ZN2nn2os19TryAcquireSemaphoreEPNS0_13SemaphoreTypeE) { RET(nat_sema_acquire_for(ARG(0), 0)); }
/* ---- what other host files call (hos.h): over both ways ----------------------------------------------------- */
int hos_guest_mutex_lock(uint64_t guest, uint64_t lr) {
    return native_sync() ? nat_mutex_lock(guest, lr) : c_hos_guest_mutex_lock(guest, lr);
}
void hos_guest_mutex_unlock(uint64_t guest, uint64_t lr) {
    if (native_sync()) nat_mutex_unlock(guest);
    else c_hos_guest_mutex_unlock(guest, lr);
}
void hos_event_signal(uint64_t guest_event) {
    if (native_sync()) nat_event_signal(guest_event);
    else c_hos_event_signal(guest_event);
}
void hos_event_init(uint64_t guest_event, int signaled, int clear_mode) {
    if (native_sync()) nat_event_init(guest_event, signaled, clear_mode);
    else c_hos_event_init(guest_event, signaled, clear_mode);
}
void hos_system_event_init(uint64_t key, int autoclear) {
    if (native_sync()) nat_event_init(key, 0, autoclear);
    else c_hos_system_event_init(key, autoclear);
}
void hos_system_event_signal(uint64_t key) {
    if (native_sync()) nat_event_signal(key);
    else c_hos_system_event_signal(key);
}
void hos_system_event_clear(uint64_t key) {
    if (native_sync()) nat_event_clear(key);
    else c_hos_system_event_clear(key);
}
#endif
