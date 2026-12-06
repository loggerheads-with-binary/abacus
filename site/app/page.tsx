// The landing page (with sign-in) is the dashboard's front door; this site is the documentation, so send visitors to it.
const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
export default function Home() {
  return (
    <>
      <meta httpEquiv="refresh" content={`0; url=${base}/docs/`} />
      <p className="p-8">
        Continue to <a href={`${base}/docs/`} className="underline">the documentation</a>.
      </p>
    </>
  );
}
