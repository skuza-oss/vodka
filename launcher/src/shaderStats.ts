// "PROGRESS" counts all containers. "prepared" counts successful containers
// in its numerator and lists skipped containers separately.
export class ShaderStats {
  done: number | null = null
  total: number | null = null
  cached: number | null = null
  newlyTranslated: number | null = null
  pipelines: number | null = null
  skipped: number | null = null
  compatibility = false

  ingest(text: string): boolean {
    const prepared = text.match(/^\s*prepared\s+(\d+)\/(\d+) shaders \((\d+) cached, (\d+) newly translated, (\d+) pipelines, (\d+) skipped\)/i)
    if (prepared) {
      const [ok, total, cached, translated, pipelines, skipped] = prepared.slice(1).map(Number)
      this.done = ok + skipped
      this.total = total
      this.cached = cached
      this.newlyTranslated = translated
      this.pipelines = pipelines
      this.skipped = skipped
      return true
    }

    const progress = text.match(/^\s*PROGRESS\s+(\d+)\/(\d+)/i)
    const counts = progress ?? text.match(/^\s*programs\s+(\d+)\s+translated\s+of\s+(\d+)/i)
    if (counts) {
      this.done = Number(counts[1])
      this.total = Number(counts[2])
      this.compatibility = !progress
      return true
    }

    // Legacy translate reports pipelines per stage. Duplicate input containers
    // say nothing about disk cache hits.
    const hits = text.match(/\b(?:cached|cache\s*hits?)[=:\s]+(\d+)/i)
    const pipes = text.match(/\bpipelines[=:\s]+(\d+)/i)
    const stage = text.match(/\bvalidated,\s+(\d+) pipelines\b/i)
    if (hits) this.cached = Number(hits[1])
    if (pipes) this.pipelines = Number(pipes[1])
    else if (stage) this.pipelines = (this.pipelines ?? 0) + Number(stage[1])
    return !!(hits || pipes || stage)
  }

  get label(): string {
    return this.compatibility ? 'Translated' : 'Processed'
  }

  summary(interrupted: boolean): string {
    const incomplete = interrupted || (!this.compatibility && this.done != null && this.total != null && this.done < this.total)
    const parts = [incomplete ? 'Shader preparation incomplete' : 'Shader preparation finished']
    if (this.done != null && this.total != null) {
      parts.push(this.label + ' ' + this.done.toLocaleString() + ' / ' + this.total.toLocaleString())
    }
    if (this.cached != null) parts.push('Cached ' + this.cached.toLocaleString())
    if (this.newlyTranslated != null) parts.push('Newly translated ' + this.newlyTranslated.toLocaleString())
    if (this.pipelines != null) parts.push('Pipelines ' + this.pipelines.toLocaleString())
    if (this.skipped != null) parts.push('Skipped ' + this.skipped.toLocaleString())
    return parts.join(' · ')
  }
}
