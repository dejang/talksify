import { useCallback, useEffect, useState, type MouseEvent, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import chatGptMark from "./chatgpt.svg";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";

type Accounts = {
  accounts: { id: string; email: string | null; signed_in: boolean; plan_enabled: boolean }[];
  active: string | null;
  welcome: boolean;
  warning: string | null;
};

const progress = {
  chatgpt_accounts: "Loading accounts…",
  chatgpt_sign_in: "Finish signing in with OpenAI in your browser.",
  chatgpt_select_account: "Switching accounts…",
  chatgpt_sign_out: "Signing out…",
  chatgpt_cancel_sign_in: "Cancelling sign-in…",
};

type Operation = keyof typeof progress;
const trigger = <Button type="button" size="sm" variant="outline" />;

type UsageLinkProps = {
  onError: (message: string) => void;
  disabled?: boolean;
  className?: string;
  children?: ReactNode;
};

export function ChatGptUsageLink({ onError, disabled, className, children = "Manage usage" }: UsageLinkProps) {
  const [opening, setOpening] = useState(false);
  const open = useCallback(async () => {
    onError("");
    setOpening(true);
    try {
      await openUrl("https://chatgpt.com/settings/usage");
    } catch {
      onError("Couldn’t open ChatGPT settings. Go to chatgpt.com/settings/usage in your browser.");
    } finally {
      setOpening(false);
    }
  }, [onError]);

  return (
    <Button type="button" size="sm" variant="link" className={className} disabled={disabled || opening} onClick={open}>
      {children} <ExternalLink aria-hidden="true" />
    </Button>
  );
}

type AccountProps = {
  disabled: boolean;
  active?: { account_id: string; email: string | null } | null;
  onChanging: (pending: boolean) => void;
};

export function ChatGptAccounts({ disabled, active, onChanging }: AccountProps) {
  const [status, setStatus] = useState<Accounts>();
  const [pending, setPending] = useState<Operation>();
  const [error, setError] = useState("");

  const run = useCallback(async (command: Exclude<Operation, "chatgpt_cancel_sign_in">, id?: string | null) => {
    setError("");
    setPending(command);
    const changing = command !== "chatgpt_accounts";
    if (changing) onChanging(true);
    try {
      const next = await (id === undefined ? invoke<Accounts>(command) : invoke<Accounts>(command, { id }));
      setStatus(next);
      if (!changing && active && !next.accounts.some(account =>
        account.id === next.active && account.id === active.account_id && account.signed_in && account.plan_enabled
      )) onChanging(false);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setPending(undefined);
      if (changing) onChanging(false);
    }
  }, [active, onChanging]);

  const cancel = useCallback(async () => {
    if (pending !== "chatgpt_sign_in") return;
    setPending("chatgpt_cancel_sign_in");
    try {
      await invoke<void>("chatgpt_cancel_sign_in");
    } catch (reason) {
      setPending(current => current === "chatgpt_cancel_sign_in" ? "chatgpt_sign_in" : current);
      setError(String(reason));
    }
  }, [pending]);

  const load = useCallback(() => {
    setStatus(undefined);
    void run("chatgpt_accounts");
  }, [run]);
  useEffect(() => {
    if (active !== undefined && !active?.email && !status && !pending && !error) load();
  }, [active, status, pending, error, load]);

  const onOpenChange = useCallback((open: boolean) => {
    if (open) load();
    else void cancel();
  }, [load, cancel]);
  const signIn = useCallback((event: MouseEvent<HTMLButtonElement>) => {
    void run("chatgpt_sign_in", event.currentTarget.value || null);
  }, [run]);
  const select = useCallback((event: MouseEvent<HTMLButtonElement>) => {
    void run("chatgpt_select_account", event.currentTarget.value);
  }, [run]);
  const signOut = useCallback((event: MouseEvent<HTMLButtonElement>) => {
    void run("chatgpt_sign_out", event.currentTarget.value);
  }, [run]);
  const acknowledge = useCallback(() => {
    setStatus(current => current && { ...current, welcome: false });
  }, []);

  const accountId = active?.account_id ?? status?.active;
  const index = status?.accounts.findIndex(account => account.id === accountId) ?? -1;
  const account = status?.accounts[index];
  const identity = active?.email ?? account?.email ?? (index >= 0 ? `Account ${index + 1}` : null);
  const planEnabled = !!active || account?.plan_enabled;
  const signingIn = pending === "chatgpt_sign_in" || pending === "chatgpt_cancel_sign_in";
  return (
    <Dialog onOpenChange={onOpenChange}>
      <DialogTrigger render={trigger} disabled={disabled || !!pending}>ChatGPT account</DialogTrigger>
      {active !== undefined && (identity || status) && (
        <p className="col-span-2 text-sm text-muted-foreground wrap-anywhere">
          {identity
            ? `Active: ${identity} · ${planEnabled ? "Plan usage enabled" : "Plan usage not enabled"}`
            : "No active ChatGPT account"}
        </p>
      )}
      <DialogContent className="max-h-[calc(100vh-2rem)] gap-4 overflow-y-auto p-5">
        <DialogHeader>
          <DialogTitle className="pr-6 text-2xl font-bold">
            {status?.welcome ? "ChatGPT plan connected" : "ChatGPT account"}
          </DialogTitle>
          <DialogDescription>
            {status?.welcome
              ? "When you choose OpenAI, requests use your ChatGPT plan or credits. Manage usage in ChatGPT settings."
              : status?.accounts.length || signingIn
                ? "OpenAI uses the active account. Changing accounts won’t switch your assistant provider."
                : "Connect your ChatGPT plan or credits. Signing in won’t switch your assistant provider or send chats to OpenAI."}
          </DialogDescription>
          {status && !status.welcome && !status.accounts.length && !signingIn && (
            <p className="text-sm text-muted-foreground">
              Sign in through your browser. Talksify saves account details and tokens in macOS Keychain. Signing out clears only the tokens.
            </p>
          )}
        </DialogHeader>
        {status?.warning && <p role="alert" className="text-sm wrap-anywhere">{status.warning}</p>}
        {error && <p role="alert" className="text-destructive wrap-anywhere">{error}</p>}
        {pending && <p role="status">{progress[pending]}</p>}
        {signingIn ? (
          <Button type="button" variant="outline" disabled={pending !== "chatgpt_sign_in"} onClick={cancel}>
            Cancel sign-in
          </Button>
        ) : status ? (
          <>
            {!status.welcome && status.accounts.length > 0 && (
              <ul className="min-h-20 divide-y overflow-y-auto border-y" aria-label="Saved accounts">
                {status.accounts.map(({ id, email, signed_in, plan_enabled }, index) => {
                  const active = id === status.active;
                  const label = (email ? email + " · " : "") + "Account " + (index + 1);
                  return (
                    <li key={id} className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 py-2.5">
                      <div className="min-w-0 flex-1 basis-44 wrap-anywhere">
                        <p className="font-semibold">{label}</p>
                        <p className="text-sm text-muted-foreground">
                          {active && <strong className="text-foreground">Active · </strong>}
                          {!signed_in ? "Signed out" : plan_enabled ? "Plan usage enabled" : "Plan usage not enabled"}
                        </p>
                      </div>
                      <div role="group" aria-label={label} className="flex flex-wrap items-center gap-1">
                        {(!signed_in || !plan_enabled) && (
                          <Button type="button" size="sm" variant="outline" value={id} disabled={!!pending} onClick={signIn}>
                            {signed_in ? "Enable plan usage" : "Sign in again"}
                          </Button>
                        )}
                        {signed_in && !active && (
                          <Button type="button" size="sm" variant="outline" value={id} disabled={!!pending} onClick={select}>
                            Make active
                          </Button>
                        )}
                        {signed_in && (
                          <Button type="button" size="sm" variant="ghost" value={id} disabled={!!pending} onClick={signOut}>
                            Sign out
                          </Button>
                        )}
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <ChatGptUsageLink className="px-0" disabled={!!pending} onError={setError} />
              {status.welcome ? (
                <Button type="button" disabled={!!pending} onClick={acknowledge}>Got it</Button>
              ) : status.accounts.length ? (
                <Button type="button" size="sm" variant="outline" disabled={!!pending} onClick={signIn}>
                  Add another account
                </Button>
              ) : (
                <Button
                  type="button"
                  className="h-[45px] w-[242px] max-w-full gap-3 rounded-[12px] bg-black font-[system-ui] text-[15px] leading-[18px] font-medium text-white hover:bg-black/85"
                  disabled={!!pending}
                  onClick={signIn}
                >
                  <img src={chatGptMark} width="21" height="21" alt="" />
                  Continue with ChatGPT
                </Button>
              )}
            </div>
          </>
        ) : error && !pending && (
          <Button type="button" variant="outline" onClick={load}>Try again</Button>
        )}
      </DialogContent>
    </Dialog>
  );
}
