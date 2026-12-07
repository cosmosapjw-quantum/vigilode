C     Reference double-precision Level-1 BLAS routines required by Netlib
C     DVODE + LINPACK (DGEFA/DGESL/DGBFA/DGBSL). Compiled under the exact
C     same -O3 -fno-fast-math policy without OpenBLAS pthread startup or
C     hidden dynamic allocations.
C
      SUBROUTINE DCOPY(N, DX, INCX, DY, INCY)
      INTEGER N, INCX, INCY, I, IX, IY
      DOUBLE PRECISION DX(*), DY(*)
      IF (N .LE. 0) RETURN
      IF (INCX .EQ. 1 .AND. INCY .EQ. 1) THEN
         DO 10 I = 1, N
            DY(I) = DX(I)
   10    CONTINUE
      ELSE
         IX = 1
         IY = 1
         IF (INCX .LT. 0) IX = (-N + 1)*INCX + 1
         IF (INCY .LT. 0) IY = (-N + 1)*INCY + 1
         DO 20 I = 1, N
            DY(IY) = DX(IX)
            IX = IX + INCX
            IY = IY + INCY
   20    CONTINUE
      END IF
      RETURN
      END
C
      SUBROUTINE DSCAL(N, DA, DX, INCX)
      INTEGER N, INCX, I, IX
      DOUBLE PRECISION DA, DX(*)
      IF (N .LE. 0 .OR. INCX .LE. 0) RETURN
      IF (INCX .EQ. 1) THEN
         DO 10 I = 1, N
            DX(I) = DA * DX(I)
   10    CONTINUE
      ELSE
         IX = 1
         DO 20 I = 1, N
            DX(IX) = DA * DX(IX)
            IX = IX + INCX
   20    CONTINUE
      END IF
      RETURN
      END
C
      SUBROUTINE DAXPY(N, DA, DX, INCX, DY, INCY)
      INTEGER N, INCX, INCY, I, IX, IY
      DOUBLE PRECISION DA, DX(*), DY(*)
      IF (N .LE. 0) RETURN
      IF (DA .EQ. 0.0D0) RETURN
      IF (INCX .EQ. 1 .AND. INCY .EQ. 1) THEN
         DO 10 I = 1, N
            DY(I) = DY(I) + DA * DX(I)
   10    CONTINUE
      ELSE
         IX = 1
         IY = 1
         IF (INCX .LT. 0) IX = (-N + 1)*INCX + 1
         IF (INCY .LT. 0) IY = (-N + 1)*INCY + 1
         DO 20 I = 1, N
            DY(IY) = DY(IY) + DA * DX(IX)
            IX = IX + INCX
            IY = IY + INCY
   20    CONTINUE
      END IF
      RETURN
      END
C
      DOUBLE PRECISION FUNCTION DDOT(N, DX, INCX, DY, INCY)
      INTEGER N, INCX, INCY, I, IX, IY
      DOUBLE PRECISION DX(*), DY(*), DTEMP
      DDOT = 0.0D0
      DTEMP = 0.0D0
      IF (N .LE. 0) RETURN
      IF (INCX .EQ. 1 .AND. INCY .EQ. 1) THEN
         DO 10 I = 1, N
            DTEMP = DTEMP + DX(I) * DY(I)
   10    CONTINUE
      ELSE
         IX = 1
         IY = 1
         IF (INCX .LT. 0) IX = (-N + 1)*INCX + 1
         IF (INCY .LT. 0) IY = (-N + 1)*INCY + 1
         DO 20 I = 1, N
            DTEMP = DTEMP + DX(IX) * DY(IY)
            IX = IX + INCX
            IY = IY + INCY
   20    CONTINUE
      END IF
      DDOT = DTEMP
      RETURN
      END
C
      INTEGER FUNCTION IDAMAX(N, DX, INCX)
      INTEGER N, INCX, I, IX
      DOUBLE PRECISION DX(*), DMAX, V
      IDAMAX = 0
      IF (N .LT. 1 .OR. INCX .LE. 0) RETURN
      IDAMAX = 1
      IF (N .EQ. 1) RETURN
      IF (INCX .EQ. 1) THEN
         DMAX = DABS(DX(1))
         DO 10 I = 2, N
            V = DABS(DX(I))
            IF (V .GT. DMAX) THEN
               IDAMAX = I
               DMAX = V
            END IF
   10    CONTINUE
      ELSE
         IX = 1
         DMAX = DABS(DX(1))
         IX = IX + INCX
         DO 20 I = 2, N
            V = DABS(DX(IX))
            IF (V .GT. DMAX) THEN
               IDAMAX = I
               DMAX = V
            END IF
            IX = IX + INCX
   20    CONTINUE
      END IF
      RETURN
      END
