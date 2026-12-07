import { Center, Loader } from "@mantine/core";
import { useEffect } from "react";
import { Navigate, Route, Routes } from "react-router-dom";
import { useAuth } from "./auth";
import { config } from "./config";
import Shell from "./Shell";
import Account from "./pages/Account";
import Approvals from "./pages/Approvals";
import Analytics from "./pages/Analytics";
import Audit from "./pages/Audit";
import ChangePassword from "./pages/ChangePassword";
import FlagDetail from "./pages/FlagDetail";
import Flags from "./pages/Flags";
import Keys from "./pages/Keys";
import AccessKeys from "./pages/AccessKeys";
import Landing from "./pages/Landing";
import Overview from "./pages/Overview";
import Segments from "./pages/Segments";
import System from "./pages/System";
import Users from "./pages/Users";

function Guard({ children }: { children: JSX.Element }) {
  const { user, loading } = useAuth();
  if (loading) return <Center h="100vh"><Loader /></Center>;
  if (!user) return <Navigate to="/" replace />;
  if (user.must_change_password) return <Navigate to="/change-password" replace />;
  return children;
}

/** "/" is the landing page for visitors and the dashboard entry for everyone else. */
function Home() {
  const { user, loading } = useAuth();
  if (loading) return <Center h="100vh"><Loader /></Center>;
  if (!user) return <Landing />;
  return <Navigate to={user.must_change_password ? "/change-password" : "/overview"} replace />;
}

/** The API reference lives in the docs site (searchable, with code samples and a playground); /api-docs just forwards there. */
function ApiReference() {
  useEffect(() => {
    window.location.replace(`${config.docsUrl}/docs/api-overview/`);
  }, []);
  return <Center h="100vh"><Loader /></Center>;
}

export default function App() {
  const { user, loading } = useAuth();
  return (
    <Routes>
      <Route path="/" element={<Home />} />
      <Route path="/login" element={loading ? null : user ? <Navigate to="/" replace /> : <Landing />} />
      <Route path="/change-password" element={loading ? null : user ? <ChangePassword /> : <Navigate to="/" replace />} />
      <Route path="/api-docs" element={<ApiReference />} />
      <Route element={<Guard><Shell /></Guard>}>
        <Route path="overview" element={<Overview />} />
        <Route path="flags" element={<Flags />} />
        <Route path="flags/:ns/:key" element={<FlagDetail />} />
        <Route path="segments" element={<Segments />} />
        <Route path="approvals" element={<Approvals />} />
        <Route path="analytics" element={<Analytics />} />
        <Route path="audit" element={<Audit />} />
        <Route path="keys" element={<Keys />} />
        <Route path="access-keys" element={<AccessKeys />} />
        <Route path="users" element={<Users />} />
        <Route path="system" element={<System />} />
        <Route path="account" element={<Account />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}
