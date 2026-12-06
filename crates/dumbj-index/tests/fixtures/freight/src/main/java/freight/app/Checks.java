package freight.app;

import static java.util.Objects.requireNonNull;
import static org.junit.Assert.*;

class Checks {
    void check(Object value) {
        requireNonNull(value);
        assertEquals(value, value);
    }
}
