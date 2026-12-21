import anthropic from '../assets/providers/anthropic.svg?url';
import antigravity from '../assets/providers/antigravity.svg?url';
import claudeCode from '../assets/providers/claude-code.svg?url';
import codex from '../assets/providers/codex.svg?url';
import gemini from '../assets/providers/gemini.svg?url';
import grok from '../assets/providers/grok.svg?url';
import lmstudio from '../assets/providers/lmstudio.svg?url';
import local from '../assets/providers/local.svg?url';
import ollama from '../assets/providers/ollama.svg?url';
import openai from '../assets/providers/openai.svg?url';
import opencode from '../assets/providers/opencode.svg?url';
import xai from '../assets/providers/xai.svg?url';

/** Same provider-to-mark mapping as the desktop's `provider_mark` (chrome.rs). */
function markFor(provider: string): string {
  switch (provider) {
    case 'codex':
    case 'codex_managed':
      return codex;
    case 'claude_code':
      return claudeCode;
    case 'opencode':
    case 'opencode-go':
      return opencode;
    case 'ollama':
      return ollama;
    case 'lmstudio':
      return lmstudio;
    case 'gemini_cli':
    case 'gemini_api':
      return gemini;
    case 'antigravity':
      return antigravity;
    case 'grok':
      return grok;
    case 'openai_api':
      return openai;
    case 'anthropic_api':
      return anthropic;
    case 'xai_api':
      return xai;
    default:
      return local;
  }
}

/** A monochrome provider mark that follows the surrounding text colour. */
export function ProviderMark({ provider, size = 16 }: { provider: string; size?: number }) {
  const url = `url("${markFor(provider)}")`;
  return (
    <span
      className="provider-mark"
      aria-hidden="true"
      style={{ width: size, height: size, WebkitMaskImage: url, maskImage: url }}
    />
  );
}
