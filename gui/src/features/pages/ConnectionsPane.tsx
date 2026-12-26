import { useEffect, useState } from "react";
import Icon from "../../components/Icon";
import { coreTest, doctor, fileDelete, fileReadOptional, fileWrite } from "../../core";
import { normalizeFingerprint, validateRemoteConnection, type RemoteCoreError } from "../../domain/remoteCore";
import { t } from "../../i18n";
import { errText } from "../../lib/model";
import { asRecord } from "../../lib/parse";
import { useAppStore } from "../../state/appStore";

type TFn = (zh: string) => string;
type ToastFn = (text: string, err?: boolean) => void;

function PaneShell({ children }: { children: React.ReactNode }) {
  return <div className="set-card">{children}</div>;
}

function Line({ title, sub, children }: { title: string; sub?: string; children?: React.ReactNode }) {
  return (
    <div className="set-line">
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

function errorMessage(error: RemoteCoreError | null, T: TFn): string {
  switch (error) {
    case "endpoint-invalid": return T("地址格式应为 tcp:// 或 tls://主机:端口。");
    case "token-required": return T("连接非本机地址需要访问令牌。");
    case "fingerprint-invalid": return T("TLS 指纹应为 64 位十六进制 SHA-256。");
    case "tls-fingerprint-required": return T("tls:// 地址需要服务器启动时打印的证书指纹。");
    default: return "";
  }
}

export default function ConnectionsPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const state = useAppStore();
  const { remoteCoreEndpoint, remoteCoreTlsFingerprint, klHome, patch } = state;
  const [tab, setTab] = useState<"local" | "other" | "ssh">("local");
  const [endpoint, setEndpoint] = useState(remoteCoreEndpoint);
  const [fingerprint, setFingerprint] = useState(remoteCoreTlsFingerprint);
  const [token, setToken] = useState("");
  const [status, setStatus] = useState("");
  const [testing, setTesting] = useState(false);
  const tokenPath = klHome ? `${klHome.replace(/[\\/]+$/, "")}/credentials/core.token` : "";

  useEffect(() => {
    setEndpoint(remoteCoreEndpoint);
    setFingerprint(remoteCoreTlsFingerprint);
  }, [remoteCoreEndpoint, remoteCoreTlsFingerprint]);

  useEffect(() => {
    if (!tokenPath) return;
    void fileReadOptional(tokenPath).then((value) => setToken((value ?? "").trim())).catch(() => undefined);
  }, [tokenPath]);

  const validate = (): boolean => {
    const error = validateRemoteConnection(endpoint, token, fingerprint);
    if (error) {
      setStatus(errorMessage(error, T));
      return false;
    }
    return true;
  };

  const test = async () => {
    if (testing || !validate()) return;
    setTesting(true);
    setStatus(T("正在测试 KL Core 连接…"));
    try {
      if (!endpoint.trim()) {
        const result = await doctor();
        setStatus(asRecord(result).ok === true ? T("当前 Core 可用。") : T("当前 Core 连接失败。"));
      } else {
        await coreTest({ endpoint: endpoint.trim(), token: token.trim() || null, tlsFingerprint: normalizeFingerprint(fingerprint) || null });
        setStatus(t("连接成功：{0}。保存并重新连接后使用此 Core。", state.lang, [endpoint.trim()]));
      }
    } catch (error) {
      setStatus(t("连接失败：{0}", state.lang, [errText(error)]));
    } finally {
      setTesting(false);
    }
  };

  const save = async () => {
    if (!validate()) return;
    const nextEndpoint = endpoint.trim();
    const nextFingerprint = normalizeFingerprint(fingerprint);
    try {
      if (tokenPath) {
        if (token.trim()) await fileWrite(tokenPath, token.trim());
        else await fileDelete(tokenPath).catch(() => undefined);
      }
      patch({ remoteCoreEndpoint: nextEndpoint, remoteCoreTlsFingerprint: nextFingerprint });
      setStatus(T("已保存。重启 KL 后生效。"));
    } catch (error) {
      showToast(errText(error), true);
    }
  };

  const clear = async () => {
    if (tokenPath) await fileDelete(tokenPath).catch(() => undefined);
    setEndpoint("");
    setFingerprint("");
    setToken("");
    patch({ remoteCoreEndpoint: "", remoteCoreTlsFingerprint: "" });
    setStatus(T("已清除。重新连接后使用本地 Core。"));
  };

  return (
    <>
      <div className="set-tabs" role="tablist" aria-label={T("连接")}>
        <button className={"set-tab" + (tab === "local" ? " active" : "")} onClick={() => setTab("local")}>{T("控制此电脑")}</button>
        <button className={"set-tab" + (tab === "other" ? " active" : "")} onClick={() => setTab("other")}>{T("控制其他设备")}</button>
        <button className={"set-tab" + (tab === "ssh" ? " active" : "")} onClick={() => setTab("ssh")}>SSH</button>
      </div>

      {tab === "local" && (
        <>
          <div className="settings-section-title">{T("可控制此电脑的设备")}</div>
          <PaneShell>
            <div className="connections-empty">
              <div className="connections-device-art" aria-hidden>
                <Icon name="monitor" size={28} />
                <Icon name="monitor" size={38} />
              </div>
              <div className="sub">{T("添加设备以远程控制此电脑")}</div>
              <button className="small-btn" onClick={() => setTab("other")}>{T("添加")}</button>
            </div>
          </PaneShell>
        </>
      )}

      {tab === "other" && (
        <>
          <div className="settings-section-title">{T("远程 KL Core")}</div>
          <PaneShell>
            <Line title={T("地址")} sub={T("另一台电脑上通过 --listen 暴露的地址")}>
              <input className="text-input" style={{ width: 260 }} value={endpoint} placeholder="tcp://192.168.1.20:8787" onChange={(event) => { setEndpoint(event.target.value); setStatus(""); }} />
            </Line>
            <Line title={T("访问令牌")} sub={T("与服务器 --token 的值一致；本机地址可留空")}>
              <input className="text-input" type="password" style={{ width: 260 }} value={token} onChange={(event) => { setToken(event.target.value); setStatus(""); }} />
            </Line>
            <Line title={T("TLS 指纹")} sub={T("使用 tls:// 时必填：KL Core 启动时打印的证书 SHA-256。tcp:// 地址请留空。")}>
              <input className="text-input" style={{ width: 260 }} value={fingerprint} placeholder={T("SHA-256（可带冒号）")} onChange={(event) => { setFingerprint(event.target.value); setStatus(""); }} />
            </Line>
            <div className="set-line connections-actions">
              <div className="grow provider-status">{status}</div>
              <button className="small-btn" disabled={testing} onClick={() => void clear()}>{T("清除")}</button>
              <button className="small-btn" disabled={testing} onClick={() => void test()}>{testing ? T("测试中…") : T("测试连接")}</button>
              <button className="small-btn light" disabled={testing} onClick={() => void save()}>{T("保存")}</button>
            </div>
          </PaneShell>
          <div className="settings-desc-line">{T("保存后重启 KL 生效；配置后不再启动本机 Core。")}</div>
        </>
      )}

      {tab === "ssh" && (
        <>
          <div className="settings-section-title">SSH</div>
          <PaneShell>
            <div className="connections-ssh-note">{T("通过 SSH 连接远程主机时会话将显示在此处")}</div>
          </PaneShell>
        </>
      )}
    </>
  );
}