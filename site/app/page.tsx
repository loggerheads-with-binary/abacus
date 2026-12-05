// The landing page (with sign-in) is the dashboard's front door; this site is the documentation, so send visitors to it.
export default function Home() {
  return (
    <>
      <meta httpEquiv="refresh" content="0; url=/docs/" />
      <p className="p-8">
        Continue to <a href="/docs/" className="underline">the documentation</a>.
      </p>
    </>
  );
}
