import { load } from '../store/index.js'
import { formatAmount } from '../report/format.js'

export async function runList() {
  const { items } = await load()
  for (const item of items) {
    const when = item.expires ? item.expires.toISOString().slice(0, 10) : '-'
    const amount = formatAmount(item.amount, item.unit).padEnd(12)
    console.log(`${item.name.padEnd(24)} ${amount} ${item.shelf.padEnd(10)} ${when}`)
  }
}
