#if !defined(GLUON_CPPFLAG) || !defined(GLUON_CFLAG)
#error environment flags were not applied
#endif

_Static_assert(sizeof GLUON_DOLLAR == sizeof "$x", "the dollar in CFLAGS was expanded");

int main(void) { return 0; }
