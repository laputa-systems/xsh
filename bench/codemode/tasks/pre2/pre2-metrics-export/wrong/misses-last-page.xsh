use svc

type Stats = {count: Int, min: Int, max: Int, sum: Int}

proc read_page(metric: Str, page: Int) -> Result[svc.Page] {
  retry [0ms, 0ms] on (svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.RateLimited {..}) {
    svc.metrics_page(metric, page)?
  }
}

cli main(metric: Str) {
  var pages = 1
  var page = 1
  var stats: Map[Stats] = {}
  while true {
    let answer = match read_page(metric, page) {
      Ok(answer) => answer
      Err(error) => {
        eprint f"metrics: cannot read page {page} of {metric}: {error.message}"
        exit 4
      }
    }

    pages = answer.pages
    for sample in answer.samples {
      if let value = sample.value {
        let next = match stats.get(sample.host) {
          Ok(old) => Stats(count: old.count + 1, min: if value < old.min { value } else { old.min }, max: if value > old.max { value } else { old.max }, sum: old.sum + value)
          Err(_) => Stats(count: 1, min: value, max: value, sum: value)
        }

        stats[sample.host] = next
      }
    }

    if page >= pages - 1 {
      break
    }

    page += 1
  }

  var text = "host,count,min,max,mean\n"
  let hosts = stats.keys() |> sort()
  for host in hosts {
    let s = stats[host]
    let mean = (2 * s.sum + s.count) / (2 * s.count)
    text += f"{host},{s.count},{s.min},{s.max},{mean}\n"
  }

  p"/work/metrics.csv".write_atomic(text)?
  print f"{hosts.len()}"
}
