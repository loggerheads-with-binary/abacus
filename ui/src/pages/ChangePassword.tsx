import { Alert, Button, Center, Paper, Stack, Text, Title } from "@mantine/core";
import { IconInfoCircle } from "@tabler/icons-react";
import { useNavigate } from "react-router-dom";
import { PasswordForm } from "../components/PasswordForm";
import { useAuth } from "../auth";

/** Shown instead of the dashboard while the account still has a temporary password. */
export default function ChangePassword() {
  const { user, refresh, logout } = useAuth();
  const nav = useNavigate();
  return (
    <Center mih="100vh" p="md">
      <Stack w={420} maw="100%" gap="lg">
        <Title order={2} ta="center">
          Choose a new password
        </Title>
        <Alert icon={<IconInfoCircle size={16} />} color="blue">
          Hi {user?.username}. This account is using a temporary password, so you need to set your own before continuing.
        </Alert>
        <Paper withBorder shadow="sm" p="lg" radius="md">
          <PasswordForm
            hasPassword={!!user?.has_password}
            onDone={async () => {
              await refresh();
              nav("/", { replace: true });
            }}
          />
        </Paper>
        <Text ta="center">
          <Button variant="subtle" size="xs" onClick={() => void logout()}>
            Sign out
          </Button>
        </Text>
      </Stack>
    </Center>
  );
}
