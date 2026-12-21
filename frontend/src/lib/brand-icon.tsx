/**
 * The brand mark, rendered once and reused by `app/icon` and `app/apple-icon`.
 *
 * It lives in `lib/` rather than next to the routes because two route files need it and duplicating
 * the markup would let the two icons drift. Colour values are the same ones the Open Graph card
 * uses (`app/og/site/route.tsx`), so a link preview, a browser tab and a home-screen shortcut all
 * show one palette.
 *
 * Satori (the renderer behind `ImageResponse`) supports flexbox only and wants an explicit
 * `display` on any element with more than one child.
 */
export function brandIconMark(size: number) {
  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        width: "100%",
        height: "100%",
        backgroundColor: "#160f10",
        color: "#e3a3a6",
      }}
    >
      <div
        style={{
          display: "flex",
          fontSize: Math.round(size * 0.52),
          fontWeight: 600,
          lineHeight: 1,
          letterSpacing: -1,
        }}
      >
        K
      </div>
      <div
        style={{
          display: "flex",
          width: Math.round(size * 0.34),
          height: Math.max(2, Math.round(size * 0.022)),
          marginTop: Math.round(size * 0.06),
          backgroundColor: "#6f5c5a",
        }}
      />
    </div>
  );
}
