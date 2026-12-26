#include <pthread.h>
#if defined(__linux__) && !defined(_REENTRANT)
#error "compiled without -pthread"
#endif
static void *run(void *value) { return value; }
int main(void) {
  pthread_t thread;
  void *value;
  return pthread_create(&thread, 0, run, 0) || pthread_join(thread, &value) || value;
}
