#if defined STATIC_VALUE
int value(void) { return VALUE + STATIC_VALUE; }
#elif defined SHARED_VALUE
int value(void) { return VALUE + SHARED_VALUE; }
#else
int value(void) { return 1; }
#endif
